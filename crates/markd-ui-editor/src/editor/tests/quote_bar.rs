//! 引用块左侧竖线：渲染态与被点进编辑态时必须画在同一个地方。
//!
//! 两态共用 `editor::view` 帧末的引用组绘制（背景 + 左侧竖线）与
//! `render::block` 的排版留白，竖线位置与文字左缘必须逐像素一致。
//! 基准必须一致（都用文字 galley 的矩形，不用 `TextEdit` 的响应矩形），
//! 否则点一下引用，竖线就横移/长高一截，用户看到的是「边框跳了一下」。
//!
//! 这里装真实字体（`markd_core_font::fonts::install`）：回退字体的行高差 3px，
//! 量不出用户实际看到的坐标。

use super::*;

struct Q {
    doc: Document,
    state: EditorState,
    theme: Theme,
    images: ImageCache,
    actions: Vec<crate::render::Action>,
    ctx: egui::Context,
}

impl Q {
    fn new(text: &str) -> Self {
        let ctx = egui::Context::default();
        markd_core_font::fonts::install(&ctx);
        Self {
            doc: Document::new(text, None),
            // 默认把「活动块」指到不存在的下标：整篇都走只读渲染路径。
            // `EditorState::default().active` 是 0，直接拿来当渲染态等于自欺欺人。
            state: EditorState {
                active: usize::MAX / 2,
                ..Default::default()
            },
            theme: Theme::get(crate::theme::ThemeKind::Light),
            images: ImageCache::new(),
            actions: Vec::new(),
            ctx,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>, w: f32) -> Vec<egui::epaint::ClippedShape> {
        let Self {
            doc,
            state,
            theme,
            images,
            actions,
            ctx,
        } = self;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, 800.0),
                )),
                events,
                ..Default::default()
            },
            |root| {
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
                        false,
                        false,
                        false,
                        true,
                        1,
                        actions,
                    );
                });
            },
        );
        // 无头环境没有渲染器消费纹理增删，必须显式清掉，否则析构会 panic。
        out.textures_delta.clear();
        out.shapes
    }

    /// 本帧画出的引用竖线包围盒。圆角 > 0 时竖线是按圆角裁切的单色 Mesh，
    /// 圆角 = 0 时退化为整高 Rect；两者都按「引用竖线色 + 宽 ≤ 8 + 高 > 8」识别。
    fn bar_rects(shapes: &[egui::epaint::ClippedShape], accent: egui::Color32) -> Vec<egui::Rect> {
        fn walk(shape: &egui::Shape, accent: egui::Color32, out: &mut Vec<egui::Rect>) {
            match shape {
                egui::Shape::Rect(r)
                    if r.fill == accent && r.rect.width() <= 8.0 && r.rect.height() > 8.0 =>
                {
                    out.push(r.rect);
                }
                egui::Shape::Mesh(m)
                    if !m.vertices.is_empty() && m.vertices.iter().all(|v| v.color == accent) =>
                {
                    let mut min = egui::pos2(f32::INFINITY, f32::INFINITY);
                    let mut max = egui::pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
                    for v in &m.vertices {
                        min.x = min.x.min(v.pos.x);
                        min.y = min.y.min(v.pos.y);
                        max.x = max.x.max(v.pos.x);
                        max.y = max.y.max(v.pos.y);
                    }
                    let rect = egui::Rect::from_min_max(min, max);
                    if rect.width() <= 8.0 && rect.height() > 8.0 {
                        out.push(rect);
                    }
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, accent, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for s in shapes {
            walk(&s.shape, accent, &mut out);
        }
        out.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        out
    }

    /// 本帧画出的引用竖线：`(左缘, 线宽, 线高)`，单位百分之一像素。
    fn bars(shapes: &[egui::epaint::ClippedShape], accent: egui::Color32) -> Vec<(i32, i32, i32)> {
        Self::bar_rects(shapes, accent)
            .into_iter()
            .map(|r| {
                (
                    (r.min.x * 100.0).round() as i32,
                    (r.width() * 100.0).round() as i32,
                    (r.height() * 100.0).round() as i32,
                )
            })
            .collect()
    }

    /// 本帧某段文字 galley 顶端的屏幕 y 坐标。
    fn text_top(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => Some(t.pos.y),
            _ => None,
        })
    }

    /// 本帧某段文字的矩形（左缘、右缘、上缘、下缘），单位同样是百分之一像素。
    /// 本测试只比左缘：右缘随软换行断点变，上下缘随本机字体行高变。
    fn text_rect(
        shapes: &[egui::epaint::ClippedShape],
        needle: &str,
    ) -> Option<(i32, i32, i32, i32)> {
        for s in shapes {
            if let egui::Shape::Text(t) = &s.shape {
                let g = t.galley.text().to_string();
                if g.contains(needle) {
                    let r = egui::Rect::from_min_size(t.pos, t.galley.size());
                    return Some((
                        (r.min.x * 100.0).round() as i32,
                        (r.max.x * 100.0).round() as i32,
                        (r.min.y * 100.0).round() as i32,
                        (r.max.y * 100.0).round() as i32,
                    ));
                }
            }
        }
        None
    }
}

/// 顶层引用的左侧竖线必须与普通段落/标题共用正文列左缘（顶格对齐），
/// 不能再整体往右多缩 8px；渲染态与编辑态都要满足。
#[test]
fn top_level_quote_bar_is_flush_with_body_left_edge() {
    for w in [520.0f32, 1280.0] {
        let mut q = Q::new("> 引用一句话\n\n正文段落");
        let mut shapes = Vec::new();
        for _ in 0..4 {
            shapes = q.frame(vec![], w);
        }
        let what = format!("渲染态 宽 {w:.0}");
        let bar = Q::bars(&shapes, q.theme.quote_bar);
        assert_eq!(bar.len(), 1, "{what}：应只有一条引用竖线");
        let (para_left, _, _, _) =
            Q::text_rect(&shapes, "正文段落").expect("夹具里应能定位正文段落");
        assert_eq!(
            bar[0].0, para_left,
            "{what}：引用竖线左缘应与正文左缘对齐（bar={:?} para_left={para_left}）",
            bar[0]
        );

        q.state.active = 0;
        q.state.focus_req = Some(0);
        q.state.last_cursor = 2;
        for _ in 0..4 {
            shapes = q.frame(vec![], w);
        }
        let what = format!("编辑态 宽 {w:.0}");
        let bar = Q::bars(&shapes, q.theme.quote_bar);
        assert_eq!(bar.len(), 1, "{what}：应只有一条引用竖线");
        let (para_left, _, _, _) =
            Q::text_rect(&shapes, "正文段落").expect("夹具里应能定位正文段落");
        assert_eq!(
            bar[0].0, para_left,
            "{what}：引用竖线左缘应与正文左缘对齐（bar={:?} para_left={para_left}）",
            bar[0]
        );
    }
}

/// 引用圆角必须四角一起生效：背景左上/左下也是圆角，左侧竖线沿圆角轮廓收口，
/// 不能再保留只有右侧圆角 + 整高直角竖线的旧画法。
#[test]
fn quote_surface_rounds_left_corners_and_clips_bar() {
    let mut q = Q::new("> 引用一句话\n\n正文段落");
    q.theme.quote_radius = 12.0;
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = q.frame(vec![], 600.0);
    }
    fn find_bg(shape: &egui::Shape, fill: egui::Color32, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) if r.fill == fill => out.push(r.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    find_bg(s, fill, out);
                }
            }
            _ => {}
        }
    }
    let mut bgs = Vec::new();
    for cs in &shapes {
        find_bg(&cs.shape, q.theme.quote_bg, &mut bgs);
    }
    let bg = bgs
        .iter()
        .max_by(|a, b| a.rect.width().total_cmp(&b.rect.width()))
        .expect("应画出引用背景");
    assert_eq!(bg.corner_radius.nw, 12, "引用背景左上角应随设置变圆");
    assert_eq!(bg.corner_radius.sw, 12, "引用背景左下角应随设置变圆");
    assert_eq!(bg.corner_radius.ne, 12);
    assert_eq!(bg.corner_radius.se, 12);

    let bars = Q::bar_rects(&shapes, q.theme.quote_bar);
    assert_eq!(bars.len(), 1, "应只有一条引用竖线：{bars:?}");
    let bar = bars[0];
    assert!(
        bar.top() > bg.rect.top() + 1.0,
        "圆角引用竖线应从左上圆弧收口，不能顶成直角：bar={bar:?} bg={:?}",
        bg.rect
    );
    assert!(
        bar.bottom() < bg.rect.bottom() - 1.0,
        "圆角引用竖线应沿左下圆弧收口，不能顶成直角：bar={bar:?} bg={:?}",
        bg.rect
    );
    assert!(
        (bar.width() - q.theme.quote_bar_width).abs() < 0.05,
        "竖线宽度应保持设置值：{} vs {}",
        bar.width(),
        q.theme.quote_bar_width
    );
}

/// `(用例名, 文档, 在引用里要找的文字)`
fn cases() -> Vec<(&'static str, String, &'static str)> {
    let long = "很长的一句話".repeat(18);
    vec![
        ("单层", "> 引用一句话\n\n正文段落".to_string(), "引用"),
        ("两层嵌套", "> > 嵌套引用\n\n正文段落".to_string(), "嵌套"),
        ("三层嵌套", "> > > 三层引用\n\n正文段落".to_string(), "三层"),
        (
            "引用前有块",
            "标题段\n\n> 引用一句话\n\n正文段落".to_string(),
            "引用",
        ),
        (
            "引用前有引用",
            "> 第一句\n\n> 第二句\n\n正文段落".to_string(),
            "第二句",
        ),
        ("长引用换行", format!("> {long}\n\n正文段落"), "很长的"),
    ]
}

#[test]
fn quote_bar_sits_in_the_same_place_in_both_states() {
    for w in [520.0f32, 1280.0] {
        for (name, src, needle) in cases() {
            // 渲染态
            let mut q = Q::new(&src);
            let quote_idx = q
                .doc
                .blocks
                .iter()
                .position(|b| b.source().starts_with('>'))
                .unwrap_or_else(|| panic!("{name}：夹具里没有引用块"));
            let mut rendered = Vec::new();
            for _ in 0..4 {
                rendered = q.frame(vec![], w);
            }
            // 编辑态：把引用块自己点进来
            let mut q2 = Q::new(&src);
            q2.state.active = quote_idx;
            q2.state.focus_req = Some(quote_idx);
            q2.state.last_cursor = 2;
            let mut editing = Vec::new();
            for _ in 0..4 {
                editing = q2.frame(vec![], w);
            }
            // 判活：编辑态真吃得下键盘输入，否则两态比的是同一份渲染代码。
            let before = q2.doc.source();
            q2.frame(vec![egui::Event::Text("X".into())], w);
            assert_ne!(
                q2.doc.source(),
                before,
                "{name}：设了 active={quote_idx} 却没进编辑态（输入没写回），本对比无效"
            );
            let what = format!("[{name}] 宽 {w:.0}");
            let r = Q::bars(&rendered, q.theme.quote_bar);
            let e = Q::bars(&editing, q.theme.quote_bar);
            assert!(!r.is_empty(), "{what}：渲染态一帧里没画出引用竖线");
            assert_eq!(
                r.len(),
                e.len(),
                "{what}：两态竖线数量不一致（r={r:?} e={e:?}）"
            );
            for ((rx, rw, rh), (ex, ew, eh)) in r.iter().zip(e.iter()) {
                assert_eq!((rx, rw), (ex, ew), "{what}：两态竖线左缘/线宽不一致");
                // 高度允许 1px 的字体量测差：渲染态 Label 与编辑态
                // TextEdit 对行高的取整能差 0.4px（本机 macOS 实测），肉眼不可见。
                assert!(
                    (rh - eh).abs() <= 100,
                    "{what}：两态竖线高度差超过容差（r={rh} e={eh}）"
                );
            }
            let (Some(a), Some(b)) = (
                Q::text_rect(&rendered, needle),
                Q::text_rect(&editing, needle),
            ) else {
                panic!("{what}：两态之一找不到引用文字，断言无从谈起");
            };
            // 文字左缘必须逐像素相同：左缘一动，竖线与正文之间的距离就变了。
            // 右缘不比：软换行的断行点两态本来就差一点（渲染态 Label 用满宽度，
            // 编辑态 TextEdit 的 desired_width 留了 8px），实测一份 120 字的长引用
            // 在 520px 宽下末行差 16px——那是「换到第几个字」的差，不是位置偏移。
            assert_eq!(
                a.0, b.0,
                "{what}：两态引用文字的左缘不一致（a={a:?} b={b:?}）"
            );
            // 纵向不做断言：两态的块上缘差多少取决于本机装了什么字体——
            // 同字号下 macOS 本地实测 0.41px，CI 的 ubuntu 跑的是回退字体、
            // 行高 18px，实测差 1.00px。把它写成阈值就是台机器-dependent 的假失败
            // （2026.11.20.4 的 CI 就是这么红的）。纵向与块高的一致性由
            // `app::tests::quote_bar_geometry_is_identical_in_both_states` 用
            // 内置回退字体钉住（含排版高度 29.0 的绝对值），那边才是确定性的。
        }
    }
}

/// 回归：引用块从渲染态点进编辑态时，整体（竖线、引用正文、后续段落）都不能
/// 向上/向下跳。曾经渲染态用零高度的 `allocate_ui_with_layout` 被横向布局垂直
/// 居中，引用正文比编辑态低约 10px；点进去时整块突然上跳，用户看到「引用跳动」。
#[test]
fn quote_text_and_bar_do_not_jump_vertically_between_states() {
    for w in [520.0f32, 1280.0] {
        for (name, src, needle) in cases() {
            let mut q = Q::new(&src);
            let quote_idx = q
                .doc
                .blocks
                .iter()
                .position(|b| b.source().starts_with('>'))
                .unwrap_or_else(|| panic!("{name}：夹具里没有引用块"));
            let mut rendered = Vec::new();
            for _ in 0..4 {
                rendered = q.frame(vec![], w);
            }
            let mut q2 = Q::new(&src);
            q2.state.active = quote_idx;
            q2.state.focus_req = Some(quote_idx);
            q2.state.last_cursor = 2;
            let mut editing = Vec::new();
            for _ in 0..4 {
                editing = q2.frame(vec![], w);
            }
            let what = format!("[{name}] 宽 {w:.0}");
            let r_bars = Q::bar_rects(&rendered, q.theme.quote_bar);
            let e_bars = Q::bar_rects(&editing, q.theme.quote_bar);
            assert_eq!(r_bars.len(), e_bars.len(), "{what}：两态竖线数量不一致");
            for (r, e) in r_bars.iter().zip(e_bars.iter()) {
                // 顶边必须重合：引用竖线就是用户最直观看到的「整块位置」；
                // 1px 容差只留给 Label 与 TextEdit 对行高的取整差。
                assert!(
                    (r.top() - e.top()).abs() <= 1.0,
                    "{what}：点进引用后竖线顶边跳了：render={r:?} edit={e:?}"
                );
                assert!(
                    (r.bottom() - e.bottom()).abs() <= 1.0,
                    "{what}：点进引用后竖线底边跳了：render={r:?} edit={e:?}"
                );
            }
            let r_text = Q::text_top(&rendered, needle).expect("渲染态找不到引用文字");
            let e_text = Q::text_top(&editing, needle).expect("编辑态找不到引用文字");
            assert!(
                (r_text - e_text).abs() <= 1.0,
                "{what}：引用文字纵向跳了：render_top={r_text} edit_top={e_text}"
            );
            // 引用下方的正文也不能跟着被顶走。
            if let (Some(rp), Some(ep)) = (
                Q::text_top(&rendered, "正文段落"),
                Q::text_top(&editing, "正文段落"),
            ) {
                assert!(
                    (rp - ep).abs() <= 1.5,
                    "{what}：引用下方段落纵向跳了：render_top={rp} edit_top={ep}"
                );
            }
        }
    }
}
