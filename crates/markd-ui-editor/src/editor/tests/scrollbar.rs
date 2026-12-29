//! 编辑区悬浮滚动条：默认隐藏、不占正文宽度；只有滚动滚轮 / 触控板时才淡入，
//! 停止滚动后淡出，单纯移动鼠标不会显形。可见时右缘是一条主题色胶囊滑块 +
//! 光标位置标记。

use super::*;

/// 悬浮条宽度（pt）：0.25 cm × 37.8，测试里写死数值以抓住常量/绘制脱节。
const TRACK_W: f32 = 0.25 * 37.8;
/// 测试窗口 800×800，CentralPanel 默认内边距 8：滚动视口内容矩形。
const VIEW_TOP: f32 = 8.0;
const VIEW_RIGHT: f32 = 792.0;
const VIEW_BOTTOM: f32 = 792.0;
/// 编辑区卡片右边框：正文矩形右缘 + CentralPanel 右内边距 8。
const CARD_RIGHT: f32 = 800.0;

#[derive(Debug)]
struct Seg {
    a: egui::Pos2,
    b: egui::Pos2,
    width: f32,
    color: egui::Color32,
}

/// 本帧画出的线段：光标位置标记由两遍 `line_segment` 组成。
fn segments(shapes: &[egui::epaint::ClippedShape]) -> Vec<Seg> {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, stroke } => Some(Seg {
                a: points[0],
                b: points[1],
                width: stroke.width,
                color: stroke.color,
            }),
            _ => None,
        })
        .collect()
}

/// 本帧真正有墨的竖向滑块：宽 `TRACK_W - 2*INSET`、贴右缘、带透明度。
fn thumbs(
    shapes: &[egui::epaint::ClippedShape],
) -> Vec<(egui::Rect, egui::Color32, egui::CornerRadius)> {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.stroke.width == 0.0
                    && r.fill.a() > 0
                    && (r.rect.width() - (TRACK_W - 2.0 * SCROLLBAR_THUMB_INSET)).abs() < 0.05
                    && r.rect.right() > 780.0
                    && r.rect.left() > 760.0 =>
            {
                Some((r.rect, r.fill, r.corner_radius))
            }
            _ => None,
        })
        .collect()
}

fn thumb(
    shapes: &[egui::epaint::ClippedShape],
) -> Option<(egui::Rect, egui::Color32, egui::CornerRadius)> {
    thumbs(shapes)
        .into_iter()
        .max_by(|a, b| a.0.height().partial_cmp(&b.0.height()).unwrap())
}

/// 滑块左右边缘反推出悬浮条区域（左右比滑块各宽 `SCROLLBAR_THUMB_INSET`）。
fn overlay_x(shapes: &[egui::epaint::ClippedShape]) -> (f32, f32) {
    let (r, _, _) = thumb(shapes).expect("应先有可见滑块");
    (
        r.left() - SCROLLBAR_THUMB_INSET,
        r.right() + SCROLLBAR_THUMB_INSET,
    )
}

/// 光标位置标记：横在悬浮条里的那条短横线。
fn marker(shapes: &[egui::epaint::ClippedShape], left: f32, right: f32) -> Option<Seg> {
    segments(shapes).into_iter().find(|s| {
        (s.a.y - s.b.y).abs() < 0.01
            && s.a.x > left
            && s.b.x < right
            && (s.width - SCROLLBAR_MARKER).abs() < 0.01
    })
}

fn marker_halo(shapes: &[egui::epaint::ClippedShape], core: &Seg) -> Option<Seg> {
    segments(shapes).into_iter().find(|s| {
        (s.a.y - s.b.y).abs() < 0.01
            && (s.width - SCROLLBAR_MARKER_HALO).abs() < 0.01
            && (s.a.y - core.a.y).abs() < 0.01
    })
}

/// 两色的最大通道差：低于这个量就当作「压在一起分不开」。
fn channel_delta(a: egui::Color32, b: egui::Color32) -> i16 {
    let (ar, ag, ab, _) = a.to_tuple();
    let (br, bg, bb, _) = b.to_tuple();
    let d = |x: u8, y: u8| (x as i16 - y as i16).abs();
    d(ar, br).max(d(ag, bg)).max(d(ab, bb))
}

/// 驱动编辑器跑若干帧，留下最后一帧的全部形状。
struct Bar {
    ctx: egui::Context,
    doc: Document,
    state: EditorState,
    theme: Theme,
    images: ImageCache,
    actions: Vec<crate::render::Action>,
    shapes: Vec<egui::epaint::ClippedShape>,
    frame_no: u64,
    source_mode: bool,
}

impl Bar {
    fn new(text: &str, active: usize) -> Self {
        Self::build(text, active, false)
    }

    fn source(text: &str, active: usize) -> Self {
        Self::build(text, active, true)
    }

    fn cold(text: &str, active: usize, source_mode: bool) -> Self {
        Self::themed(text, active, source_mode, crate::theme::ThemeKind::Light)
    }

    fn themed(text: &str, active: usize, source_mode: bool, kind: crate::theme::ThemeKind) -> Self {
        let ctx = egui::Context::default();
        markd_core_font::fonts::install(&ctx);
        Self {
            ctx,
            doc: Document::new(text, None),
            state: EditorState {
                active,
                ..Default::default()
            },
            theme: Theme::get(kind),
            images: ImageCache::new(),
            actions: Vec::new(),
            shapes: Vec::new(),
            frame_no: 0,
            source_mode,
        }
    }

    fn build(text: &str, active: usize, source_mode: bool) -> Self {
        let mut me = Self::cold(text, active, source_mode);
        me.idle(3);
        me
    }

    fn idle(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let Self {
            ctx,
            doc,
            state,
            theme,
            images,
            actions,
            shapes,
            frame_no,
            source_mode,
        } = self;
        *frame_no += 1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 800.0),
            )),
            time: Some(*frame_no as f64 / 60.0),
            events,
            ..Default::default()
        };
        let source = *source_mode;
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    theme,
                    ctx,
                    images,
                    None,
                    &[],
                    source,
                    false,
                    false,
                    false,
                    1,
                    actions,
                );
            });
        });
        *shapes = out.shapes.clone();
        out.textures_delta.clear();
    }

    /// 鼠标在编辑区中间移动：悬浮条应显形，但不改滚动偏移。
    fn move_pointer(&mut self, pos: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
    }

    /// 在编辑区中央滚轮 / 触控板滑动。
    fn wheel(&mut self, delta: egui::Vec2, modifiers: egui::Modifiers) {
        self.frame(vec![
            egui::Event::PointerMoved(egui::pos2(400.0, 400.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers,
            },
        ]);
    }

    /// 让悬浮条进入显形状态，再多跑两帧让 egui 的滚动条交互真正打开。
    /// 不再靠移动鼠标显形——现在只有滚动才会显形。
    fn reveal(&mut self) {
        self.state.scrollbar_active_at = Some(self.frame_no as f64 / 60.0);
        self.idle(2);
    }

    /// 按下 + 松开 + 两帧落地，与 `support::click_blank` 同一套节奏。
    fn click(&mut self, pos: egui::Pos2) {
        self.frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        self.idle(2);
    }
}

fn list_doc(items: usize) -> String {
    (0..items).map(|i| format!("条目 {i}\n\n")).collect()
}

fn first_visible_item(b: &Bar) -> Option<usize> {
    b.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(x) => x.galley.text().split("条目 ").nth(1).and_then(|n| {
                n.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .ok()
            }),
            _ => None,
        })
        .min()
}

/// 宽度、圆角、标记尺寸等视觉常量仍保持旧版调好的一套。
#[test]
fn scrollbar_width_is_tuned_so_thumb_and_marker_fill_the_strip() {
    assert_eq!(SCROLLBAR_WIDTH, TRACK_W);
    assert!((SCROLLBAR_WIDTH - 9.45).abs() < 0.001);
    assert_eq!(SCROLLBAR_CARD_PAD, 8.0);
    assert_eq!(SCROLLBAR_THUMB_INSET, 1.0);
    assert_eq!(SCROLLBAR_MARKER_INSET, 1.0);
    assert_eq!(SCROLLBAR_THUMB_RADIUS, 4);
    assert_eq!(SCROLLBAR_MARKER, 2.0);
    assert_eq!(SCROLLBAR_MARKER_HALO, 4.0);
}

/// 核心诉求：默认完全看不到滚动条，编辑区不预留条带、宽度不被打折。
#[test]
fn scrollbar_is_hidden_by_default_even_for_long_docs() {
    let b = Bar::new(&list_doc(400), 0);
    assert!(
        thumb(&b.shapes).is_none(),
        "没有滚动 / 指针活动时不该画出滑块"
    );
    assert!(
        marker(&b.shapes, VIEW_RIGHT - TRACK_W, VIEW_RIGHT).is_none(),
        "隐藏时也不该画光标位置标记"
    );
    // 没有常驻轨道底色，也没有分隔线：旧版那条 8.316pt 的实条已经被彻底去掉。
    let vertical_lines = segments(&b.shapes)
        .into_iter()
        .filter(|s| (s.a.x - s.b.x).abs() < 0.01 && s.a.x > 760.0)
        .count();
    assert_eq!(vertical_lines, 0, "右缘不该再有常显分隔线");
}

/// 真正把滚动条改成悬浮条：不占正文宽度、egui 自带滑块完全透明（由主题色自绘）。
#[test]
fn editor_scroll_style_is_floating_and_does_not_allocate_width() {
    let ctx = egui::Context::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut checked = false;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 800.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        egui::CentralPanel::default().show(root, |ui| {
            apply_scrollbar_style(ui, &theme);
            let s = ui.spacing().scroll;
            assert!(s.floating, "编辑区滚动条必须是悬浮条");
            assert_eq!(s.floating_allocated_width, 0.0, "悬浮条不能预留正文宽度");
            assert_eq!(s.bar_width, SCROLLBAR_WIDTH);
            assert_eq!(s.dormant_handle_opacity, 0.0);
            assert_eq!(s.active_handle_opacity, 0.0);
            assert_eq!(s.interact_handle_opacity, 0.0);
            assert_eq!(s.dormant_background_opacity, 0.0);
            assert_eq!(s.active_background_opacity, 0.0);
            assert_eq!(s.interact_background_opacity, 0.0);
            checked = true;
        });
    });
    out.textures_delta.clear();
    assert!(checked, "测试帧应真的执行了 apply_scrollbar_style");
}

/// 滚动滚轮后滑块立刻出现；停止活动超过保持 + 淡出时长后自动消失。
#[test]
fn wheel_shows_scrollbar_then_it_fades_out() {
    let mut b = Bar::new(&list_doc(400), 0);
    assert!(thumb(&b.shapes).is_none(), "前提：默认隐藏");
    b.wheel(egui::vec2(0.0, -80.0), egui::Modifiers::NONE);
    assert!(thumb(&b.shapes).is_some(), "滚轮一滚，滑块就该出现");
    assert!(b.state.scroll_offset > 0.0, "前提：滚轮确实滚了文档");
    // egui 的滚轮平滑会再滚十几帧；等它彻底停下后，再从“最后一次滚动”开始计时。
    b.idle(20);
    assert!(thumb(&b.shapes).is_some(), "刚停下时滑块仍在保持期");
    let hold_frames = ((SCROLLBAR_HOLD_SECS + SCROLLBAR_FADE_SECS) * 60.0).ceil() as usize + 4;
    b.idle(hold_frames);
    assert!(
        thumb(&b.shapes).is_none(),
        "停止滚动约 {hold_frames} 帧后滑块应完全淡出"
    );
}

/// 鼠标在编辑区滑动 / 悬停到右缘都不会让滚动条显形；只有滚动滚轮才显示。
#[test]
fn pointer_movement_does_not_show_scrollbar() {
    let mut b = Bar::new(&list_doc(400), 0);
    for pos in [
        egui::pos2(420.0, 320.0),
        egui::pos2(VIEW_RIGHT - 8.0, 300.0),
        egui::pos2(VIEW_RIGHT - 3.0, 500.0),
        egui::pos2(200.0, 650.0),
    ] {
        b.move_pointer(pos);
        assert!(
            thumb(&b.shapes).is_none(),
            "只是把鼠标滑到 {pos:?}、没有滚轮，不该显示滚动条"
        );
        assert_eq!(b.state.scroll_offset, 0.0, "只是移动鼠标，不该滚动正文");
    }
    b.idle(10);
    assert!(thumb(&b.shapes).is_none(), "悬停时滚动条仍应保持隐藏");
}

/// 内容不满一屏：即使滚轮 / 移动鼠标也不该凭空出现滚动条。
#[test]
fn short_document_has_no_scrollbar() {
    let mut b = Bar::new("只有一行。\n", 0);
    assert!(thumb(&b.shapes).is_none());
    b.wheel(egui::vec2(0.0, -80.0), egui::Modifiers::NONE);
    assert!(
        thumb(&b.shapes).is_none(),
        "短文档没有可滚动内容就不显示滚动条"
    );
    b.idle(2);
    assert!(thumb(&b.shapes).is_none());
}

/// 滑块的颜色跟着主题走：浅色/深色都由主题推导，不是 egui 默认灰。
#[test]
fn thumb_color_follows_the_theme() {
    let mut light = Bar::themed(&list_doc(400), 55, false, crate::theme::ThemeKind::Light);
    light.reveal();
    let (_, thumb_l, _) = thumb(&light.shapes).expect("浅色主题应出现滑块");
    assert_eq!(thumb_l, scrollbar_thumb_color(&light.theme, false, false));
    assert_eq!(thumb_l.a(), 255, "保持期内滑块应完全不透明");

    let mut dark = Bar::themed(&list_doc(400), 55, false, crate::theme::ThemeKind::Dark);
    dark.reveal();
    let (_, thumb_d, _) = thumb(&dark.shapes).expect("深色主题应出现滑块");
    assert_eq!(thumb_d, scrollbar_thumb_color(&dark.theme, false, false));
    assert!(
        channel_delta(thumb_l, thumb_d) > 100,
        "两套主题的滑块必须有明显色差：{thumb_l:?} / {thumb_d:?}"
    );
}

/// 悬停到滑块上要换色（提示可拖动），移开后恢复淡出的静止色。
#[test]
fn thumb_recolors_when_hovered() {
    let mut b = Bar::new(&list_doc(400), 55);
    b.reveal();
    let (rect, idle_fill, _) = thumb(&b.shapes).expect("滑块");
    assert_eq!(idle_fill, scrollbar_thumb_color(&b.theme, false, false));

    b.move_pointer(rect.center());
    let (_, hover_fill, _) = thumb(&b.shapes).expect("悬停时滑块仍应可见");
    assert_eq!(
        hover_fill,
        scrollbar_thumb_color(&b.theme, true, false),
        "指针停在滑块上应换成悬停色"
    );
    assert_ne!(idle_fill, hover_fill, "悬停色必须与静止色可区分");
}

/// 滑块是落在悬浮条中央的圆润胶囊：左右各留 `SCROLLBAR_THUMB_INSET`、圆角 3。
#[test]
fn thumb_is_an_inset_pill_inside_the_overlay() {
    let mut b = Bar::new(&list_doc(400), 55);
    b.reveal();
    let (rect, _, radius) = thumb(&b.shapes).expect("滑块");
    assert_eq!(radius, egui::CornerRadius::same(SCROLLBAR_THUMB_RADIUS));
    assert!(
        (rect.right() + SCROLLBAR_THUMB_INSET - CARD_RIGHT).abs() < 0.05,
        "滑块应贴住编辑区卡片右边框：right={}，卡片右边框 {CARD_RIGHT}",
        rect.right()
    );
    assert!(
        (rect.width() - (TRACK_W - 2.0 * SCROLLBAR_THUMB_INSET)).abs() < 0.05,
        "滑块宽 {} 与预期不符",
        rect.width()
    );
}

/// 超长文档里滑块要遵守 egui 的最短长度，不能短到看不见。
#[test]
fn thumb_respects_min_length_on_long_docs() {
    let min = egui::Style::default().spacing.scroll.handle_min_length;
    let mut b = Bar::new(&list_doc(10000), 55);
    b.reveal();
    let (rect, _, radius) = thumb(&b.shapes).expect("超长文档滑块");
    assert!(
        (rect.height() - min).abs() < 0.01,
        "10000 条的文档里滑块应夹到下限 {min}，实测 {}",
        rect.height()
    );
    assert_eq!(radius, egui::CornerRadius::same(SCROLLBAR_THUMB_RADIUS));
}

/// 光标位置标记跟着活动块走：文档开头在上半、结尾在下半。
#[test]
fn marker_follows_the_caret_down_the_document() {
    let text = list_doc(400);
    let mut top = Bar::new(&text, 0);
    top.reveal();
    let (left, right) = overlay_x(&top.shapes);
    let m_top = marker(&top.shapes, left, right).expect("可见时应有光标标记");
    assert!(m_top.a.y - VIEW_TOP < 12.0, "首块标记该在条带顶端");

    let last = top.doc.blocks.len().saturating_sub(1);
    let mut bottom = Bar::new(&text, last);
    bottom.reveal();
    let (left2, right2) = overlay_x(&bottom.shapes);
    let m_bottom = marker(&bottom.shapes, left2, right2).expect("可见时应有光标标记");
    assert!(
        VIEW_BOTTOM - m_bottom.a.y < 12.0,
        "末块（{last}）标记该在条带底端，实际 y={}",
        m_bottom.a.y
    );
    assert!(m_top.a.y < m_bottom.a.y);
    assert!(m_bottom.a.x > left2 && m_bottom.b.x < right2);
}

/// 标记在活动块中心：块在视口内、被滚出视口都按排版表算，一个口径。
#[test]
fn marker_sits_at_the_active_block_centre() {
    for i in [5usize, 55] {
        let mut b = Bar::new(&list_doc(60), i);
        b.reveal();
        let (left, right) = overlay_x(&b.shapes);
        let m = marker(&b.shapes, left, right).expect("应有光标标记");
        let caret = b.state.layout.top(i) + b.state.layout.height_of(i) * 0.5;
        let total = b.state.layout.total_height();
        let expect = VIEW_TOP + (caret / total).clamp(0.0, 1.0) * (VIEW_BOTTOM - VIEW_TOP);
        assert!(
            (m.a.y - expect).abs() < 2.0,
            "活动块 {i} 的标记 y={}，排版表算出来应是 {expect:.2}",
            m.a.y
        );
    }
}

/// 标记描两遍（纸色光晕 + 核心），两遍颜色不同，滑块与底色上都分得开。
#[test]
fn marker_is_outlined_for_contrast() {
    let mut b = Bar::new(&list_doc(400), 55);
    b.reveal();
    let (left, right) = overlay_x(&b.shapes);
    let core = marker(&b.shapes, left, right).expect("标记核心");
    let halo = marker_halo(&b.shapes, &core).expect("标记光晕");
    let expect_len = TRACK_W - 2.0 * SCROLLBAR_MARKER_INSET;
    assert!(
        (core.b.x - core.a.x - expect_len).abs() < 0.05,
        "标记应与滑块同宽，实测 {}，应为 {expect_len}",
        core.b.x - core.a.x
    );
    assert_eq!(core.color, scrollbar_marker_color(&b.theme));
    assert_ne!(core.color, b.theme.text, "标记不应直接用刺眼正文色");
    assert_eq!(halo.color, b.theme.bg);
    assert_ne!(core.color, halo.color, "两遍同色等于只画一遍");
}

/// 浅深两套主题下，标记核心、光晕与滑块之间都要有足够色差。
#[test]
fn marker_stays_visible_over_thumb_and_background() {
    for kind in [
        crate::theme::ThemeKind::Light,
        crate::theme::ThemeKind::Dark,
    ] {
        let mut b = Bar::themed(&list_doc(400), 55, false, kind);
        b.reveal();
        let (left, right) = overlay_x(&b.shapes);
        let (_, thumb_fill, _) = thumb(&b.shapes).expect("滑块");
        let core = marker(&b.shapes, left, right).expect("标记核心");
        let halo = marker_halo(&b.shapes, &core).expect("标记光晕");
        assert!(
            channel_delta(core.color, b.theme.bg) >= 40,
            "{kind:?}：核心 {:?} 与编辑区底色 {:?} 分不开",
            core.color,
            b.theme.bg
        );
        assert!(
            channel_delta(core.color, thumb_fill) >= 40,
            "{kind:?}：核心 {:?} 与滑块 {:?} 分不开",
            core.color,
            thumb_fill
        );
        assert!(
            channel_delta(halo.color, thumb_fill) >= 40,
            "{kind:?}：光晕 {:?} 与滑块 {:?} 分不开",
            halo.color,
            thumb_fill
        );
    }
}

/// 拖动“已经显形”的滑块真的会滚文档，而且不改活动块。
#[test]
fn dragging_the_visible_thumb_scrolls_the_document() {
    let mut b = Bar::new(&list_doc(400), 0);
    b.reveal();
    let (rect, _, _) = thumb(&b.shapes).expect("滑块");
    let from = rect.center();
    assert_eq!(first_visible_item(&b), Some(0), "前提：开头在视口里");
    b.frame(vec![
        egui::Event::PointerMoved(from),
        egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
    ]);
    for k in 1..=10 {
        b.frame(vec![egui::Event::PointerMoved(egui::pos2(
            from.x,
            from.y + k as f32 * 30.0,
        ))]);
    }
    b.frame(vec![egui::Event::PointerButton {
        pos: egui::pos2(from.x, from.y + 300.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }]);
    b.idle(2);
    let after = first_visible_item(&b).expect("拖动后仍有可见条目");
    assert!(after > 0, "沿滑块拖 300pt 后视口还停在开头（首块 {after}）");
    assert_eq!(b.state.active, 0, "拖滚动条不该改活动块");
}

/// 显形后拖滑块：滑块位置跟着正文滚动下移，左右留白 / 宽度保持不变。
#[test]
fn thumb_moves_down_when_dragged() {
    let mut b = Bar::new(&list_doc(400), 55);
    b.reveal();
    let (before, _, _) = thumb(&b.shapes).expect("滑块");
    let from = before.center();
    b.frame(vec![
        egui::Event::PointerMoved(from),
        egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
    ]);
    for k in 1..=6 {
        b.frame(vec![egui::Event::PointerMoved(egui::pos2(
            from.x,
            from.y + k as f32 * 40.0,
        ))]);
    }
    let (moved, _, _) = thumb(&b.shapes).expect("拖动后仍有滑块");
    assert!(
        moved.top() > before.top() + 1.0,
        "向下拖之后滑块该下移：{} → {}",
        before.top(),
        moved.top()
    );
    assert!(
        (moved.width() - before.width()).abs() < 0.05,
        "拖动不应改变滑块宽度"
    );
    assert!(
        (moved.right() - before.right()).abs() < 0.01,
        "拖动不应改变滑块右缘位置"
    );
}

/// 显示出来的滚动条滑块不会误触“点空白把光标甩到文末”。
#[test]
fn clicking_the_visible_scrollbar_is_not_a_blank_click() {
    let text = list_doc(6);
    let mut margin = Bar::new(&text, 3);
    let n = margin.doc.blocks.len();
    assert!(
        (12..=13).contains(&n),
        "前提：六个段落各占一块并带空行块：{n}"
    );
    assert_eq!(margin.state.active, 3, "前提：起点不在文末");
    // 正文下方空白：仍然落到最后一块。
    margin.click(egui::pos2(400.0, 700.0));
    assert_eq!(margin.state.active, n - 1, "点正文下方空白应落到最后一块");
    assert_eq!(
        margin.ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, n - 1))),
        "空白点击后最后一块的 TextEdit 必须持有焦点"
    );

    // 滚动条显形后，点滑块不能当空白点击。
    let mut bar = Bar::new(&list_doc(40), 3);
    bar.reveal();
    let (rect, _, _) = thumb(&bar.shapes).expect("滑块应显形");
    bar.click(rect.center());
    assert_eq!(bar.state.active, 3, "点在滚动条滑块上不该被当成点空白");
}

/// 隐藏状态下滚动条不抢点击：在长文档里尚未滚动时，右缘仍可当普通空白处理。
#[test]
fn hidden_scrollbar_does_not_intercept_clicks() {
    // 起点放到第一个列表项：不同块间距下 y=120 落在哪个列表项会变化，
    // 只要点击真正落到编辑区（而不是被隐藏滚动条拦截），active 必然前移。
    let mut b = Bar::new(&list_doc(40), 0);
    assert!(thumb(&b.shapes).is_none(), "前提：默认隐藏");
    // 直接用按下/松开（不带 PointerMoved）；没有滚动时滚动条始终隐藏。
    let pos = egui::pos2(VIEW_RIGHT - 4.0, 120.0);
    b.frame(vec![egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    }]);
    b.frame(vec![egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }]);
    b.idle(2);
    assert!(
        b.state.active > 0,
        "滚动条隐藏时右缘不该拦截空白点击（active={}）",
        b.state.active
    );
}

/// 任务列表复选框按参考网页绘制：未完成 18px 白底描边方框，
/// 完成态紫紫渐变圆角方框 + 白色对勾；不受滚动条配色影响。
#[test]
fn task_checkboxes_use_reference_visuals() {
    let mut text = String::from("- [ ] 待办任务\n\n- [x] 已完成任务\n");
    for i in 0..80 {
        text.push_str(&format!("\n- 条目 {i}"));
    }
    let mut b = Bar::new(&text, 0);
    b.reveal();
    let unchecked: Vec<_> = b
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - 18.0).abs() < 0.01
                    && (r.rect.height() - 18.0).abs() < 0.01
                    && r.fill.a() > 0 =>
            {
                Some(r.fill)
            }
            _ => None,
        })
        .collect();
    assert_eq!(unchecked.len(), 1, "未完成任务应画一个 18px 描边复选框");
    assert_eq!(
        unchecked[0],
        egui::Color32::WHITE,
        "未完成复选框应为参考页白底"
    );
    let outline = b.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Rect(r) => {
            (r.rect.width() - 18.0).abs() < 0.01
                && (r.rect.height() - 18.0).abs() < 0.01
                && (r.stroke.width - 1.5).abs() < 0.01
        }
        _ => false,
    });
    assert!(outline, "未完成复选框应有 1.5px 描边");

    let gradient = b.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Mesh(mesh) => {
            mesh.vertices.len() == 25
                && mesh
                    .vertices
                    .iter()
                    .map(|v| v.color)
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    > 10
        }
        _ => false,
    });
    assert!(gradient, "完成态复选框应画 24 点圆角轮廓的紫紫渐变背景");

    let white_check = b.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Path(p) => {
            matches!(p.stroke.color, egui::epaint::ColorMode::Solid(c) if c == egui::Color32::WHITE)
                && p.stroke.width > 1.0
                && p.points.len() >= 3
        }
        egui::Shape::LineSegment { stroke, .. } => {
            stroke.color == egui::Color32::WHITE && stroke.width > 1.0
        }
        _ => false,
    });
    assert!(white_check, "完成态复选框应画白色对勾");

    let (_, thumb_fill, _) = thumb(&b.shapes).expect("长文档显形后应有滑块");
    assert_eq!(thumb_fill, scrollbar_thumb_color(&b.theme, false, false));
}

// ------------------------------------------------------------------ 源码模式

/// 源码模式共用同一套悬浮条与标记：显形后画滑块与光标标记，配色一致。
#[test]
fn source_mode_has_the_same_overlay_thumb_and_marker() {
    let mut b = Bar::source(&list_doc(400), 0);
    assert!(thumb(&b.shapes).is_none(), "源码模式默认也隐藏");
    b.reveal();
    let (left, right) = overlay_x(&b.shapes);
    let m = marker(&b.shapes, left, right).expect("源码模式可见时有光标标记");
    let (_, fill, _) = thumb(&b.shapes).expect("源码模式滑块");
    assert_eq!(fill, scrollbar_thumb_color(&b.theme, false, false));
    assert!(m.a.y - VIEW_TOP < 24.0, "光标在第一行，标记 y={}", m.a.y);
}

#[derive(Debug)]
struct HStrip {
    thumb: egui::Rect,
    thumb_fill: egui::Color32,
    thumb_radius: egui::CornerRadius,
}

fn hstrip(shapes: &[egui::epaint::ClippedShape], theme: &Theme) -> Option<HStrip> {
    let want = scrollbar_thumb_color(theme, false, false);
    shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Rect(r)
            if r.stroke.width == 0.0
                && r.fill.a() > 0
                && r.rect.top() > 700.0
                && r.rect.width() > 100.0
                && r.rect.height() < 30.0
                && (r.fill == want || r.fill == scrollbar_thumb_color(theme, true, false)) =>
        {
            Some(HStrip {
                thumb: r.rect,
                thumb_fill: r.fill,
                thumb_radius: r.corner_radius,
            })
        }
        _ => None,
    })
}

/// 源码模式横向悬浮条：默认隐藏、滚动后显形，主题色胶囊且随横向滚动右移。
#[test]
fn horizontal_scrollbar_is_hidden_until_scrolling_then_tracks_offset() {
    let long = format!("{} tail", "x".repeat(300));
    for kind in [
        crate::theme::ThemeKind::Light,
        crate::theme::ThemeKind::Dark,
    ] {
        let mut b = Bar::themed(&long, 0, true, kind);
        assert!(
            hstrip(&b.shapes, &b.theme).is_none(),
            "{kind:?}：源码长行默认也不显示横向滚动条"
        );
        b.reveal();
        let h = hstrip(&b.shapes, &b.theme)
            .unwrap_or_else(|| panic!("{kind:?}：显形后应出现横向主题色滑块"));
        assert_eq!(h.thumb_fill, scrollbar_thumb_color(&b.theme, false, false));
        let expect_radius = (h.thumb.height() * 0.5)
            .floor()
            .clamp(1.0, SCROLLBAR_THUMB_RADIUS as f32) as u8;
        assert_eq!(h.thumb_radius, egui::CornerRadius::same(expect_radius));
        assert!(
            h.thumb.top() > VIEW_BOTTOM - TRACK_W && h.thumb.bottom() < VIEW_BOTTOM + 0.01,
            "{kind:?}：横向滑块应贴在视口底缘内侧，实测 {:?}",
            h.thumb
        );

        let before = h.thumb.left();
        for _ in 0..8 {
            b.frame(vec![
                egui::Event::PointerMoved(egui::pos2(400.0, 400.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(-60.0, 0.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::SHIFT,
                },
            ]);
        }
        let moved =
            hstrip(&b.shapes, &b.theme).unwrap_or_else(|| panic!("{kind:?}：滚动后仍应有横向滑块"));
        assert!(
            moved.thumb.left() > before + 1.0,
            "{kind:?}：横向滚动后滑块应右移，实测 {before:.1} → {:.1}",
            moved.thumb.left()
        );
    }
}

/// 短文档没有横向滚动：即便显形也不该凭空画一条横向滑块。
#[test]
fn short_document_has_no_horizontal_thumb() {
    let mut b = Bar::source("short line", 0);
    b.reveal();
    assert!(hstrip(&b.shapes, &b.theme).is_none());
}
