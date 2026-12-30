//! 「真拖一遍」验收矩阵：跨块拖拽必须在各块类型（含行内代码、加粗、链接、
//! 标题、引用、列表、任务项、代码块、表格、公式）上都成立，并且选中的文字
//! 必须与指针落点逐字相等——只选中一部分同样算失败。
//!
//! 与 `selection.rs` 的互补点：那里直接喂固定坐标；这里从渲染结果里取「某块
//! 第 k 个字符插入点」的真实屏幕坐标，逐帧模拟鼠标，因此对版式位移（换行、
//! 行高、标记露出、块间距）敏感，和用户实际操作一致。

use super::*;

/// 跑一帧，返回这一帧画出的全部文字形状（落点 + galley），按绘制顺序。
fn one_frame(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    events: Vec<egui::Event>,
) -> Vec<(egui::Pos2, std::sync::Arc<egui::Galley>)> {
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
            let mut actions: Vec<crate::render::Action> = Vec::new();
            let _ = show_editor(
                ui,
                doc,
                state,
                theme,
                &c,
                images,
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
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some((t.pos, t.galley.clone())),
            _ => None,
        })
        .collect()
}

/// 该块可见文本里最长的一段连续非空白词，用来在 galley 里认出这块。
fn needle(doc: &Document, idx: usize) -> Option<String> {
    let plain = doc.blocks[idx].plain();
    plain
        .split_whitespace()
        .map(|w| w.chars().take(12).collect::<String>())
        .filter(|w| !w.is_empty())
        .max_by_key(|w| w.chars().count())
}

/// galley 内第 ch 个插入点的屏幕坐标。
fn char_pos(origin: egui::Pos2, g: &egui::Galley, ch: usize) -> egui::Pos2 {
    let r = g.pos_from_cursor(egui::text::CCursor::new(ch));
    origin + r.center().to_vec2()
}

/// 跑一帧并返回这一帧产生的动作（勾选、激活、拖选上报等），用于验证
/// 「行带扩到圆点/复选框那片空白」不会抢走可点击控件的事件。
fn one_frame_actions(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    events: Vec<egui::Event>,
) -> Vec<crate::render::Action> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 900.0),
        )),
        events,
        ..Default::default()
    };
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let _ = ctx.run_ui(input, |root| {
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
                false,
                false,
                false,
                false,
                1,
                &mut actions,
            );
        });
    });
    actions
}

/// 两点之间按 `step` 像素分步，保证 egui 判定为拖动。
fn path(a: egui::Pos2, b: egui::Pos2, step: f32) -> Vec<egui::Pos2> {
    let steps = ((b - a).length().ceil() / step).max(1.0) as usize;
    (1..=steps)
        .map(|k| {
            let t = k as f32 / steps as f32;
            egui::pos2(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
        })
        .collect()
}

/// 跑一帧，返回这一帧画出的全部「选区底色」矩形（按颜色筛出，描边宽度 0，
/// 正是 `selection_shapes` / 叠色那两种产出的形状）。
/// 文本块用不透明的 `theme.selection`；代码块、表格叠在内容之上的是同色 alpha=110。
fn one_frame_rects_color(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    events: Vec<egui::Event>,
    color: egui::Color32,
) -> Vec<egui::Rect> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 900.0),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(input, |root| {
        egui::CentralPanel::default().show(root, |ui| {
            let c = ui.ctx().clone();
            let mut actions: Vec<crate::render::Action> = Vec::new();
            let _ = show_editor(
                ui,
                doc,
                state,
                theme,
                &c,
                images,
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
    // 选区底色是整包 `Shape::Vec` 回填到预留槽位的，要递归展开才看得到里面的矩形。
    fn walk(shape: &egui::Shape, color: egui::Color32, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(r) if r.fill == color && r.stroke.width == 0.0 => out.push(r.rect),
            egui::Shape::Vec(v) => {
                for s in v {
                    walk(s, color, out);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for cs in &out.shapes {
        walk(&cs.shape, color, &mut rects);
    }
    rects
}

/// 文本块那套不透明选区底色。
fn one_frame_rects(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    events: Vec<egui::Event>,
) -> Vec<egui::Rect> {
    one_frame_rects_color(ctx, doc, state, theme, images, events, theme.selection)
}

struct Rig {
    ctx: egui::Context,
    theme: Theme,
    images: ImageCache,
}

impl Rig {
    fn new() -> Self {
        Rig {
            ctx: egui::Context::default(),
            theme: Theme::get(crate::theme::ThemeKind::Light),
            images: ImageCache::new(),
        }
    }

    fn frame(&mut self, doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>) {
        one_frame(&self.ctx, doc, state, &self.theme, &mut self.images, events);
    }

    /// 块的 (落点, galley)。渲染态与编辑态都取得到。
    fn galley(
        &mut self,
        doc: &mut Document,
        state: &mut EditorState,
        idx: usize,
    ) -> Option<(egui::Pos2, std::sync::Arc<egui::Galley>)> {
        let n = needle(doc, idx)?;
        let shapes = one_frame(&self.ctx, doc, state, &self.theme, &mut self.images, vec![]);
        shapes.into_iter().find(|(_, g)| g.text().contains(&n))
    }

    /// 块内第 ch 个字符（galley 下标，超界则钳到段末）的屏幕坐标，
    /// 连同它对应的「所见文本」下标——编辑态 galley 里含 0.1px 隐藏标记，
    /// 两者不同，必须换算后才能和选区坐标对齐。
    fn aim(
        &mut self,
        doc: &mut Document,
        state: &mut EditorState,
        idx: usize,
        ch: usize,
    ) -> Option<(egui::Pos2, usize)> {
        let (o, g) = self.galley(doc, state, idx)?;
        let ch = ch.min(g.text().chars().count());
        let plain = doc.blocks.get(idx).map(|b| b.plain()).unwrap_or_default();
        Some((
            char_pos(o, &g, ch),
            crate::render::plain_char_index(&g, &plain, ch),
        ))
    }

    /// 依次经过若干航点拖动：按下 → 逐点分步移动 → 松开。
    fn drag(
        &mut self,
        doc: &mut Document,
        state: &mut EditorState,
        way: &[egui::Pos2],
    ) -> Option<(usize, usize, usize, usize)> {
        let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let first = way[0];
        self.frame(
            doc,
            state,
            vec![egui::Event::PointerMoved(first), btn(first, true)],
        );
        let mut last = first;
        for seg in way.windows(2) {
            for p in path(seg[0], seg[1], 6.0) {
                self.frame(doc, state, vec![egui::Event::PointerMoved(p)]);
                last = p;
            }
        }
        self.frame(doc, state, vec![btn(last, false)]);
        state.cross_sel
    }

    /// 跑一帧并返回这一帧产生的动作。
    fn actions(
        &mut self,
        doc: &mut Document,
        state: &mut EditorState,
        events: Vec<egui::Event>,
    ) -> Vec<crate::render::Action> {
        one_frame_actions(&self.ctx, doc, state, &self.theme, &mut self.images, events)
    }

    /// 当前选区在屏幕上铺了哪些底色矩形。
    fn sel_rects(&mut self, doc: &mut Document, state: &mut EditorState) -> Vec<egui::Rect> {
        one_frame_rects(&self.ctx, doc, state, &self.theme, &mut self.images, vec![])
    }

    /// 指定颜色的选区底色矩形（代码块/表格叠在内容之上的是半透明那种）。
    fn sel_rects_color(
        &mut self,
        doc: &mut Document,
        state: &mut EditorState,
        color: egui::Color32,
    ) -> Vec<egui::Rect> {
        one_frame_rects_color(
            &self.ctx,
            doc,
            state,
            &self.theme,
            &mut self.images,
            vec![],
            color,
        )
    }

    /// 先点一下目标块并让焦点落地，复现「用户先点进段落、再拖动」的前置状态。
    fn click_into(&mut self, doc: &mut Document, state: &mut EditorState, idx: usize) -> bool {
        let (o, g) = self.galley(doc, state, idx).expect("块可定位");
        let mid = char_pos(o, &g, g.text().chars().count() / 2);
        let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.frame(
            doc,
            state,
            vec![egui::Event::PointerMoved(mid), btn(mid, true)],
        );
        self.frame(doc, state, vec![btn(mid, false)]);
        for _ in 0..3 {
            self.frame(doc, state, vec![]);
        }
        self.ctx.memory(|m| m.focused().is_some())
    }
}

/// 归一化选区：起点在前。
fn norm(sel: (usize, usize, usize, usize)) -> (usize, usize, usize, usize) {
    let (a, ac, b, bc) = sel;
    if (a, ac) <= (b, bc) {
        (a, ac, b, bc)
    } else {
        (b, bc, a, ac)
    }
}

/// 按选区端点算出「本应选中」的文本，口径与 `cross_sel_text` 一致
/// （表格/公式这类非文本块作为端点时整块计入；代码块正文按字符可映射，精确截断）。
fn expected_text(doc: &Document, sel: (usize, usize, usize, usize)) -> String {
    let (s, sc, e, ec) = norm(sel);
    let mut out: Vec<String> = Vec::new();
    for i in s..=e {
        let Some(b) = doc.blocks.get(i) else { continue };
        let plain = b.plain();
        let len = plain.chars().count();
        let atomic = (i == s || i == e)
            && !crate::editor::selection::text_selection_block(b)
            && !crate::editor::selection::line_selectable_block(b);
        let a0 = if i == s && !atomic { sc.min(len) } else { 0 };
        let a1 = if i == e && !atomic { ec.min(len) } else { len };
        if a0 < a1 {
            out.push(plain.chars().skip(a0).take(a1 - a0).collect());
        }
    }
    out.join("\n\n")
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 判据：①选区存在；②覆盖块区间正确；③选中文字与指针落点逐字相等。
fn verify(
    doc: &Document,
    sel: Option<(usize, usize, usize, usize)>,
    want_blocks: (usize, usize),
    tag: &str,
) -> Result<(usize, usize), String> {
    let Some(sel) = sel else {
        return Err(format!("{tag}：没有建立任何选区（cross_sel = None）"));
    };
    let n = norm(sel);
    if (n.0, n.2) != want_blocks {
        return Err(format!(
            "{tag}：覆盖块区间 {}..={}，应为 {}..={}（选区 {n:?}）",
            n.0, n.2, want_blocks.0, want_blocks.1
        ));
    }
    let got = crate::editor::selection::cross_sel_text(doc, Some(sel)).unwrap_or_default();
    let want = expected_text(doc, sel);
    if squash(&got) != squash(&want) {
        return Err(format!(
            "{tag}：选中文字与落点不符（选区 {n:?}）。\n    应选「{}」\n    实选「{}」",
            squash(&want),
            squash(&got)
        ));
    }
    Ok((n.1, n.3))
}

/// 活动块（编辑态、含行内代码）：从段首拖到段中若干档位，终点必须逐字准确。
#[test]
fn active_paragraph_with_inline_code_drag_endpoints_are_exact() {
    let src = "先看 `inline_code` 这段，后面接足够长的中文让它必然换行到第二行去，\
               第二行的末尾才是我要选到的地方，继续再补一句更长一些的话凑够两行有余量，\
               再加第三行内容确保排版一定会折行，这样拖到最后一个字的时候才能验证终点落全。\n\n另一段。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut state = EditorState::default();
    let focused = rig.click_into(&mut doc, &mut state, 0);
    assert!(focused, "点进块后应取得键盘焦点（前置状态与真实应用一致）");
    let gchars = rig
        .galley(&mut doc, &mut state, 0)
        .map(|(_, g)| g.text().chars().count())
        .expect("块 0 可定位");
    let mut fails: Vec<String> = Vec::new();
    for frac in [0.25f32, 0.5, 0.75, 1.0] {
        let target = ((gchars as f32) * frac).round() as usize;
        let st = &mut state;
        let a = rig.aim(&mut doc, st, 0, target).expect("目标可定位");
        let s0 = rig.aim(&mut doc, st, 0, 0).expect("段首可定位");
        let sel = rig.drag(&mut doc, st, &[s0.0, a.0]);
        match verify(
            &doc,
            sel,
            (0, 0),
            &format!("活动块（focused）拖到 {frac:.2} 处，plain 终点 {}", a.1),
        ) {
            Ok((_, ec)) => {
                if ec != a.1 {
                    fails.push(format!("拖到 {frac:.2}：终点字符 {ec} ≠ 落点 {}", a.1));
                }
            }
            Err(e) => fails.push(e),
        }
    }
    assert!(fails.is_empty(), "\n{}", fails.join("\n"));
}

/// 回归：按下前光标停在行内代码正文首字前（反引号按部分源码模式露出）时起拖，
/// 拖选期间必须冻结标记露出状态——不能起拖后突然把反引号收起导致整行变窄、
/// 指针映射漂移，表现为「行内代码拖选有时只能选中一部分」。
#[test]
fn revealed_inline_code_keeps_layout_stable_during_drag() {
    let src = "前文 `inline_code` 后面还有一段文字，拖选应当完整覆盖行内代码与后文内容。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let open_tick = src.chars().position(|c| c == '`').expect("应有反引号");
    let close_tick = src
        .chars()
        .enumerate()
        .filter(|(_, c)| *c == '`')
        .nth(1)
        .map(|(i, _)| i)
        .expect("应有闭合反引号");
    let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    // 点进段落，把光标放到开反引号之后、代码正文首字之前（真实点击，不直接改
    // `last_cursor`，否则下一帧会被 TextEdit 自己的光标状态覆盖回去）。
    let click_cursor_at = |rig: &mut Rig, doc: &mut Document, st: &mut EditorState, pos| {
        rig.frame(
            doc,
            st,
            vec![egui::Event::PointerMoved(pos), btn(pos, true)],
        );
        rig.frame(doc, st, vec![btn(pos, false)]);
        for _ in 0..3 {
            rig.frame(doc, st, vec![]);
        }
    };

    let mut fails = Vec::new();
    // 先确定块内缓冲字符数（含隐藏反引号），终点取闭合反引号后四个字。
    let mut probe = EditorState::default();
    rig.click_into(&mut doc, &mut probe, 0);
    let gchars = rig
        .galley(&mut doc, &mut probe, 0)
        .map(|(_, g)| g.text().chars().count())
        .expect("块可定位");
    let end_buf = (close_tick + 1 + 4).min(gchars);
    for (tag, a_ch, b_ch) in [("正向", 0usize, end_buf), ("反向", end_buf, 0usize)] {
        let mut st = EditorState::default();
        // 隐藏的反引号只有 0.1px 宽，插入点 3 与 4 几乎重合；往右偏 1.5px
        // 落在代码首字左半边，最近插入点才是「反引号之后、正文首字之前」。
        let tick_pos = rig
            .aim(&mut doc, &mut st, 0, open_tick + 1)
            .expect("开反引号后插入点可定位")
            .0
            + egui::vec2(1.5, 0.0);
        click_cursor_at(&mut rig, &mut doc, &mut st, tick_pos);
        assert_eq!(
            st.last_cursor,
            open_tick + 1,
            "{tag}：光标应停在行内代码正文首字前（反引号露出）"
        );
        rig.frame(&mut doc, &mut st, vec![]);
        let a = rig.aim(&mut doc, &mut st, 0, a_ch).expect("起点可定位");
        let b = rig.aim(&mut doc, &mut st, 0, b_ch).expect("终点可定位");
        let sel = rig.drag(&mut doc, &mut st, &[a.0, b.0]);
        let want = if tag == "正向" {
            b.1
        } else {
            // 反向拖选时被按下的那个字必须包含在选区内（锚点取字符格右界）。
            let plain = doc.blocks[0].plain();
            crate::render::grapheme_end_at(&plain, a.1).min(plain.chars().count())
        };
        match verify(&doc, sel, (0, 0), tag) {
            Ok((_, ec)) if ec != want => {
                fails.push(format!("{tag}：终点字符 {ec} ≠ 落点 {want}"));
            }
            Ok(_) => {}
            Err(e) => fails.push(e),
        }
    }
    assert!(fails.is_empty(), "\n{}", fails.join("\n"));
}

/// 渲染态（活动块是另一块）含行内代码段落：同样逐档校验终点。
#[test]
fn rendered_paragraph_with_inline_code_drag_endpoints_are_exact() {
    let src = "第一段是活动块，光标留在这里，长度也够长一些以便换行看看效果差别。\n\n\
               第二段含 `inline_code` 行内代码，后面接足够长的中文让它必然换行到第二行去，\
               还要继续加长，好让拖选跨越两行以上，最后一个字之后应能作为终点。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut state = EditorState::default();
    state.active = 0;
    let gchars = rig
        .galley(&mut doc, &mut state, 2)
        .map(|(_, g)| g.text().chars().count())
        .expect("块 2 可定位");
    let mut fails: Vec<String> = Vec::new();
    for frac in [0.3f32, 0.6, 1.0] {
        let target = ((gchars as f32) * frac).round() as usize;
        let a = rig
            .aim(&mut doc, &mut state, 2, target)
            .expect("目标可定位");
        let s0 = rig.aim(&mut doc, &mut state, 0, 0).expect("起点可定位");
        let sel = rig.drag(&mut doc, &mut state, &[s0.0, a.0]);
        match verify(&doc, sel, (0, 2), &format!("渲染态块 2 拖到 {frac:.1} 处")) {
            Ok((_, ec)) if ec != a.1 => {
                fails.push(format!("拖到 {frac:.1}：终点字符 {ec} ≠ 落点 {}", a.1))
            }
            Ok(_) => {}
            Err(e) => fails.push(e),
        }
    }
    assert!(fails.is_empty(), "\n{}", fails.join("\n"));
}

/// 标题在上、段落在下：双向拖选，选中文字逐字相等。
#[test]
fn heading_then_paragraph_drag_is_exact_both_ways() {
    let src = "# 标题在上，标题行高比正文大，拖动经过它的上下留白时端点不能丢\n\n\
               标题下面的段落，足够长会换行，用来检查从标题拖进来时会不会只选中半截，\
               这里再补一句确保它跨到第二行末尾。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut fails: Vec<String> = Vec::new();
    for (tag, from, to) in [("标题→段落末", 0usize, 2usize), ("段落→标题首", 2, 0)] {
        let mut st = EditorState::default();
        let a = rig.aim(&mut doc, &mut st, from, 0).expect("起点");
        let n = rig
            .galley(&mut doc, &mut st, to)
            .map(|(_, g)| g.text().chars().count())
            .expect("终点块");
        let b = rig.aim(&mut doc, &mut st, to, n).expect("终点");
        let sel = rig.drag(&mut doc, &mut st, &[a.0, b.0]);
        if let Err(e) = verify(&doc, sel, (0, 2), tag) {
            fails.push(e);
        }
    }
    assert!(fails.is_empty(), "\n{}", fails.join("\n"));
}

/// 富文档相邻块两两拖选：每一对的选中文字都要逐字相等。
#[test]
fn adjacent_block_pairs_drag_is_exact() {
    let src = "# 标题甲\n\n普通段落乙的文字内容，这里要足够长以便换行看看第二行的效果如何。\n\n\
               含 `行内代码` 的段落丙，指针会从代码片的底色上经过。\n\n\
               **粗体** 与 [链接](https://e.com) 的段落丁。\n\n> 引用文字戊。\n\n\
               - 列表项己一\n- 列表项己二\n\n1. 有序项庚\n\n- [ ] 任务项辛\n\n\
               ```rust\nfn main() {}\n```\n\n| 表甲 | 表乙 |\n|:--|--:|\n| 一 | 二 |\n\n\
               $$\nx^2+y^2=z^2\n$$\n\n段落壬结尾，最后一个字之后应能作为终点。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let grabbable: Vec<usize> = (0..doc.blocks.len())
        .filter(|i| {
            rig.galley(&mut doc, &mut EditorState::default(), *i)
                .is_some()
        })
        .collect();
    let mut fails: Vec<String> = Vec::new();
    for w in grabbable.windows(2) {
        let (a, b) = (w[0], w[1]);
        let mut st = EditorState::default();
        let pa = rig.aim(&mut doc, &mut st, a, 0).expect("起点");
        let n = rig
            .galley(&mut doc, &mut st, b)
            .map(|(_, g)| g.text().chars().count())
            .expect("终点块");
        let pb = rig.aim(&mut doc, &mut st, b, n).expect("终点");
        let sel = rig.drag(&mut doc, &mut st, &[pa.0, pb.0]);
        let want = (a.min(b), a.max(b));
        if let Err(e) = verify(
            &doc,
            sel,
            want,
            &format!(
                "块 {a}「{}」→ 块 {b}「{}」",
                needle(&doc, a).unwrap_or_default(),
                needle(&doc, b).unwrap_or_default()
            ),
        ) {
            fails.push(e);
        }
    }
    assert!(fails.is_empty(), "相邻块拖选未通过：\n{}", fails.join("\n"));
}

/// 跨过代码块 / 表格 / 公式这类原子块：整块必须进入选区。
#[test]
fn drag_across_atomic_blocks_includes_them_whole() {
    let src = "上面一段文字，作为拖选起点，够长会换行一下看看效果如何。\n\n\
               ```python\nprint('原子代码块')\n```\n\n| 甲列 | 乙列 |\n|:--|--:|\n| 丙 | 丁 |\n\n\
               $$\n\\int_0^1 x\\,dx\n$$\n\n下面一段文字，作为拖选终点，最后一个字之后要能选全。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let last = doc.blocks.len() - 1;
    let a = rig.aim(&mut doc, &mut st, 0, 0).expect("起点");
    let n = rig
        .galley(&mut doc, &mut st, last)
        .map(|(_, g)| g.text().chars().count())
        .expect("终点块");
    let b = rig.aim(&mut doc, &mut st, last, n).expect("终点");
    let sel = rig.drag(&mut doc, &mut st, &[a.0, b.0]);
    let copied = squash(&crate::editor::selection::cross_sel_text(&doc, sel).unwrap_or_default());
    for key in [
        "上面一段文字",
        "print",
        "原子代码块",
        "甲列",
        "乙列",
        "丙",
        "丁",
        "下面一段文字",
    ] {
        assert!(
            copied.contains(key),
            "跨过原子块的拖选漏了「{key}」，实选「{copied}」（选区 {sel:?}）"
        );
    }
    verify(&doc, sel, (0, last), "跨过代码块/表格/公式的拖选").unwrap_or_else(|e| panic!("{e}"));
}

/// 代码块里拖选：按下点落在代码正文里就按字符精确锚定，只选中拖过的那两行。
/// 之前代码块是「原子块」，一拖就把整块所有代码一起选中（用户反馈的 bug）。
#[test]
fn drag_inside_code_block_selects_lines_not_whole_block() {
    let src =
        "前言一段\n\n```python\nprint('第一行')\nx = 2\nprint('第三行')\nlast = 4\n```\n\n后记一段";
    let mut doc = Document::new(src, None);
    // 前言(0) / 空行(1) / 代码块(2) / 空行(3) / 后记(4)；active=0 → 代码块是渲染态。
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let code = doc.blocks[2].plain();
    // 第 k 行行首在代码正文里的字符下标。
    let at = |k: usize| -> usize {
        code.split('\n')
            .take(k)
            .map(|l| l.chars().count() + 1)
            .sum()
    };
    let a = rig
        .aim(&mut doc, &mut st, 2, at(1))
        .expect("第二行行首可定位");
    let b = rig
        .aim(&mut doc, &mut st, 2, at(3))
        .expect("第四行行首可定位");
    let sel = rig
        .drag(&mut doc, &mut st, &[a.0, b.0])
        .expect("代码块内拖选应建立选区");
    assert_eq!(
        norm(sel),
        (2, at(1), 2, at(3)),
        "选区应正好是从第二行行首拖到第四行行首"
    );
    let copied = crate::editor::selection::cross_sel_text(&doc, Some(norm(sel))).unwrap();
    assert_eq!(
        copied,
        code.chars()
            .skip(at(1))
            .take(at(3) - at(1))
            .collect::<String>(),
        "只该复制拖过的那两行，实选 {copied:?}"
    );
    assert!(
        copied.contains("x = 2") && copied.contains("print('第三行')"),
        "拖过的两行都该在选区里，实选 {copied:?}"
    );
    assert!(
        !copied.contains("last") && !copied.contains("第一行"),
        "没拖到的行不该被选进来，实选 {copied:?}"
    );

    // 高亮也只铺那两行：最后一行的文字上不该有选区色。
    let hi = rig.sel_rects_color(
        &mut doc,
        &mut st,
        crate::render::selection_overlay(&rig.theme),
    );
    let last_line = rig
        .galley(&mut doc, &mut st, 2)
        .map(|(o, g)| {
            let n = g.text().chars().count();
            egui::pos2(
                o.x + 6.0,
                o.y + g
                    .pos_from_cursor(egui::text::CCursor::new(n - 1))
                    .center()
                    .y,
            )
        })
        .expect("末行可定位");
    assert!(
        !hi.iter().any(|r| r.contains(last_line)),
        "没拖到的最后一行不该被高亮：底色 {hi:?}"
    );

    // 按退格删掉这段精确选区：只有选中的两行消失，其余代码原样保留。
    crate::editor::selection::apply_cross_sel_edit(&mut doc, &mut st, None);
    let after = doc.blocks[2].plain();
    assert_eq!(
        after.trim_end_matches('\n'),
        "print('第一行')\nlast = 4",
        "删除应严格只作用于选中的那两行，实际 {after:?}"
    );
}

/// 从活动代码块里往外拖：锚点必须落在按下那个字符。
/// 代码块的多行缓冲里换行符也计入所见文本，早先按「跳过换行」的下标换算，
/// 锚点会整体往上挪几行，表现为「从第三行拖出去却把第一行也带走」。
#[test]
fn drag_out_of_active_code_block_anchors_at_pressed_char() {
    let src = "```text\nline one aaa\nline two bbb\nline three ccc\n```\n\n后面独立的一段文字";
    let mut doc = Document::new(src, None);
    // 代码块(0) / 空行(1) / 段落(2)
    let mut rig = Rig::new();
    let mut st = EditorState {
        active: 2,
        ..Default::default()
    };
    assert!(rig.click_into(&mut doc, &mut st, 0), "点进代码块应拿到焦点");
    for _ in 0..2 {
        rig.frame(&mut doc, &mut st, vec![]);
    }
    assert!(matches!(
        doc.blocks.get(st.active),
        Some(Block::Code { .. })
    ));
    let code = doc.blocks[0].plain();
    let at = |k: usize| -> usize {
        code.split('\n')
            .take(k)
            .map(|l| l.chars().count() + 1)
            .sum()
    };
    let a = rig
        .aim(&mut doc, &mut st, 0, at(2))
        .expect("第三行行首可定位");
    let n = rig
        .galley(&mut doc, &mut st, 2)
        .map(|(_, g)| g.text().chars().count())
        .expect("段落可定位");
    let b = rig.aim(&mut doc, &mut st, 2, n).expect("段落末尾可定位");
    let sel = rig
        .drag(&mut doc, &mut st, &[a.0, b.0])
        .expect("从代码块拖到段落应建立跨块选区");
    let n = norm(sel);
    assert_eq!(
        (n.0, n.1),
        (0, at(2)),
        "锚点应落在按下的第三行行首（字符 {}），实际选区 {n:?}",
        at(2)
    );
    let copied = crate::editor::selection::cross_sel_text(&doc, Some(n)).unwrap();
    assert!(
        copied.starts_with("line three ccc"),
        "复制文本应从按下的那行开始，实选 {copied:?}"
    );
}

/// 跟着指针回到表格。否则端点停在「刚才那个已上报过精确字符的段落」，复制结果
/// 会带上用户没有选中的内容。
#[test]
fn drag_back_from_overshoot_clamps_endpoint_to_pointer_block() {
    let src = "起点段落零，先让指针从它下面经过。\n\n\
               中间段落一，指针从这里起拖。\n\n\
               | 表头甲 | 表头乙 |\n|:--|--:|\n| 单元一 | 单元二 |\n\n\
               尾部段落三，指针先拖过这里，再退回上面的表格。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let s0 = rig.aim(&mut doc, &mut st, 2, 0).expect("起拖点");
    let tail = rig
        .galley(&mut doc, &mut st, 6)
        .map(|(_, g)| g.text().chars().count())
        .expect("尾块可定位");
    let far = rig.aim(&mut doc, &mut st, 6, tail).expect("overshoot 落点");
    let tbl = rig.galley(&mut doc, &mut st, 4).expect("表格可定位");
    let back = egui::pos2(tbl.0.x + 10.0, tbl.0.y + tbl.1.rect.height() * 0.5);
    let sel = rig.drag(&mut doc, &mut st, &[s0.0, far.0, back]);
    let n = norm(sel.expect("退回表格后仍应有选区"));
    assert_eq!(
        (n.0, n.2),
        (2, 4),
        "端点应跟随指针回到表格块 4，实际选区 {n:?}"
    );
    let copied = crate::editor::selection::cross_sel_text(&doc, sel).unwrap_or_default();
    assert!(
        !squash(&copied).contains("尾部段落三"),
        "端点在表格，复制里不该有表格之后的段落，实选「{}」",
        squash(&copied)
    );
}

/// 嵌套列表整段拖选（用户截图场景）：三层缩进的每个条目、每一行文字都必须
/// 完整进入选区——条目之间断开、缩进越深越选不上，都算失败。
#[test]
fn nested_list_drag_selects_every_item_completely() {
    let src = "- 有哪些大模型应用开发框架呢\n  \
               - 截止到2025年7月26日，GitHub统计数据：\n    \
               - LangChain：这些工具里出现最早、最成熟的，适合复杂任务分解和单智能体应用\n    \
               - Llamalndex：专注于高效的索引和检索，适合 RAG 场景。\n  \
               - 但是主要的核心功能都是有的，有待进一步成熟\n\
               - SemanticKernel：也称为sk，微软推出的，对于C#同学来说，那就是5颗星";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let last = doc.blocks.len() - 1;
    let a = rig.aim(&mut doc, &mut st, 0, 0).expect("首条目可定位");
    let n = rig
        .galley(&mut doc, &mut st, last)
        .map(|(_, g)| g.text().chars().count())
        .expect("末条目可定位");
    let b = rig
        .aim(&mut doc, &mut st, last, n)
        .expect("末条目末尾可定位");
    let sel = rig.drag(&mut doc, &mut st, &[a.0, b.0]);
    let copied = squash(&crate::editor::selection::cross_sel_text(&doc, sel).unwrap_or_default());
    let mut missing: Vec<String> = Vec::new();
    for (i, blk) in doc.blocks.iter().enumerate() {
        let want = squash(&blk.plain());
        if !want.is_empty() && !copied.contains(&want) {
            missing.push(format!("条目 {i}「{}」未完整选中", blk.plain()));
        }
    }
    assert!(
        missing.is_empty(),
        "嵌套列表拖选漏项（选区 {:?}）：\n{}\n实选「{}」",
        sel,
        missing.join("\n"),
        copied
    );
}

/// 指针落在「文字之外」的行带里也必须能拖选（用户截图场景）：嵌套列表的圆点、
/// 任务复选框、缩进那片空白都属于这一行——在那片空白里按下要能锚定本条目，
/// 缩进越深越不能失效。终点用行末字符，避免和「指针在行首」的语义混在一起。
#[test]
fn drag_started_in_bullet_and_indent_margin_anchors() {
    let src = "- 顶层条目甲，按下点在它的圆点空白里\n\n  \
               - 二级条目乙，指针经过这里\n\n    \
               - 三级条目丙，指针经过这里\n\n  \
               - [ ] 任务条目丁，复选框左边同样是本行\n\n- 尾条目戊，不该被选中";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let mut fails: Vec<String> = Vec::new();
    // 行带内的按下点：文字左缘往左 4/10/16px（圆点、复选框、缩进都在这段里）。
    for back in [4.0f32, 10.0, 16.0] {
        let g0 = rig.galley(&mut doc, &mut st, 0).expect("条目 0 可定位");
        let a = egui::pos2(g0.0.x - back, g0.0.y + g0.1.rect.height() * 0.5);
        // 事项之间隔了空行：条目 k 所在列表块下标 = 2k。
        let n3 = rig
            .galley(&mut doc, &mut st, 6)
            .map(|(_, g)| g.text().chars().count())
            .expect("条目 3 可定位");
        let b = rig
            .aim(&mut doc, &mut st, 6, n3)
            .expect("条目 3 末尾可定位");
        let sel = rig.drag(&mut doc, &mut st, &[a, b.0]);
        match sel {
            None => fails.push(format!("左移 {back:.0}px 按下起拖：完全没有选区")),
            Some(s) => {
                let n = norm(s);
                if (n.0, n.2) != (0, 6) {
                    fails.push(format!(
                        "左移 {back:.0}px 按下起拖：覆盖块 {}..={}，应为 0..=6（选区 {n:?}）",
                        n.0, n.2
                    ));
                }
                let copied = squash(
                    &crate::editor::selection::cross_sel_text(&doc, Some(s)).unwrap_or_default(),
                );
                for i in 0..=3 {
                    let want = squash(&doc.blocks[i * 2].plain());
                    if !want.is_empty() && !copied.contains(&want) {
                        fails.push(format!(
                            "左移 {back:.0}px：条目 {i}「{}」没被完整选中",
                            doc.blocks[i * 2].plain()
                        ));
                    }
                }
                if copied.contains(&squash(&doc.blocks[8].plain())) {
                    fails.push(format!("左移 {back:.0}px：终点之后的条目 4 也被选进来了"));
                }
            }
        }
    }
    assert!(fails.is_empty(), "\n{}", fails.join("\n"));
}

/// 拖进上一行的行带（圆点/缩进那片空白）时，端点必须落到该行的第一个字符，
/// 不能停在更靠后的块上——表现为「拖到某一行就是选不上」。
#[test]
fn drag_into_bullet_margin_extends_to_line_start() {
    let src = "- 顶层条目甲，从这里起拖\n\n  \
               - 二级条目乙，中间经过\n\n    \
               - 三级条目丙，终点落在它的圆点空白里\n\n- 尾条目丁";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let a = rig.aim(&mut doc, &mut st, 0, 0).expect("条目 0 起点");
    let g2 = rig.galley(&mut doc, &mut st, 4).expect("条目 2 可定位");
    let body_x = g2.0.x + g2.1.pos_from_cursor(egui::text::CCursor::new(0)).left();
    let b = egui::pos2(body_x - 10.0, g2.0.y + g2.1.rect.height() * 0.5);
    let sel = rig.drag(&mut doc, &mut st, &[a.0, b]);
    let n = norm(sel.expect("拖进圆点空白应建立选区"));
    assert_eq!(
        (n.0, n.2),
        (0, 4),
        "端点应跟随指针进入条目 2，实际选区 {n:?}"
    );
    assert_eq!(
        n.3, 0,
        "指针在条目 2 行首左侧，终点应落在该行第 0 个字符，实际 {}",
        n.3
    );
    let copied = squash(&crate::editor::selection::cross_sel_text(&doc, sel).unwrap_or_default());
    for i in 0..=1 {
        let want = squash(&doc.blocks[i * 2].plain());
        assert!(
            copied.contains(&want),
            "条目 {i}「{}」应被完整选中，实选「{copied}」",
            doc.blocks[i * 2].plain()
        );
    }
    assert!(
        !copied.contains(&squash(&doc.blocks[4].plain())),
        "终点在条目 2 行首，不该把条目 2 的文字也选进来"
    );
}

/// 高亮必须铺满整行带：圆点/缩进那片空白、行尾右侧空白都要有底色，
/// 否则用户看到的是断成一截一截，误以为「拖不动、没选中」。
#[test]
fn selection_highlight_paints_bullet_indent_and_line_tail() {
    // 截图那种混合形态：三层缩进、任务复选框、行内代码，逐条都要铺满行带。
    let src = "- 顶层条目甲，整行都要有底色\n\n  \
               - 二级条目乙，整行都要有底色\n\n    \
               - 三级条目丙，带 `inline_code` 也要整行有底色\n\n  \
               - [ ] 任务条目丁，复选框那片也要有底色\n\n- 尾条目戊，不该有底色";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let g0 = rig.galley(&mut doc, &mut st, 0).expect("条目 0 可定位");
    let body_x0 = g0.0.x + g0.1.pos_from_cursor(egui::text::CCursor::new(0)).left();
    let a = egui::pos2(body_x0 - 10.0, g0.0.y + g0.1.rect.height() * 0.5);
    let g3 = rig.galley(&mut doc, &mut st, 6).expect("条目 3 可定位");
    let n3 = g3.1.text().chars().count();
    let b = rig
        .aim(&mut doc, &mut st, 6, n3)
        .expect("条目 3 末尾可定位");
    let sel = rig.drag(&mut doc, &mut st, &[a, b.0]);
    assert!(sel.is_some(), "行带内起拖应建立选区");
    let rects = rig.sel_rects(&mut doc, &mut st);
    let mut fails: Vec<String> = Vec::new();
    for i in 0..=3 {
        let (o, g) = rig.galley(&mut doc, &mut st, i * 2).expect("条目可定位");
        let mid_y = o.y + g.rect.height() * 0.5;
        let text_x = o.x
            + g.rows
                .first()
                .map_or(0.0, |r| r.rect_without_leading_space().left());
        let Some(r) = rects
            .iter()
            .find(|r| r.contains(egui::pos2(text_x + 2.0, mid_y)))
        else {
            fails.push(format!("条目 {i} 这一行没有任何选区底色矩形"));
            continue;
        };
        if r.left() > text_x - 5.0 {
            fails.push(format!(
                "条目 {i} 底色没铺到圆点/缩进区：底色左缘 {:.1}，文字左缘 {:.1}",
                r.left(),
                text_x
            ));
        }
        if r.right() < o.x + g.rect.width() {
            fails.push(format!(
                "条目 {i} 底色没铺到行尾：底色右缘 {:.1}，文字右缘 {:.1}",
                r.right(),
                o.x + g.rect.width()
            ));
        }
    }
    assert!(fails.is_empty(), "\n{}", fails.join("\n"));
    // 反面：终点之后的条目不能有底色，否则就是「铺过头」，选区边界不可信。
    let (o4, g4) = rig.galley(&mut doc, &mut st, 8).expect("尾条目可定位");
    let mid4 = o4.y + g4.rect.height() * 0.5;
    assert!(
        !rects
            .iter()
            .any(|r| r.contains(egui::pos2(o4.x + 2.0, mid4))),
        "终点之后的尾条目 4 不该有选区底色"
    );
}

/// 行带向左扩到「复选框那片空白」后，点复选框仍然只能切换勾选，不能被文字行
/// 抢走点击、顺带把条目切进编辑态（用户会看到「想勾一下，结果源码露出来了」）。
#[test]
fn click_task_checkbox_toggles_without_activating_edit() {
    let src = "- [ ] 任务条目甲，点在复选框上\n- [ ] 任务条目乙";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let (o, g) = rig.galley(&mut doc, &mut st, 0).expect("条目 0 可定位");
    // 复选框在文字左缘再往左约 24..5px 这段里，取其中 12px 处。
    // 活动列表的锚点在内容列左缘，任务复选框盒在标记槽内居中（槽宽 32、盒宽 18），
    // 取盒心点击（不是正文左缘再往左猜偏移，正文列由首行 `leading_space` 决定）。
    let row0 = g.rows.first().expect("首行存在");
    let p = egui::pos2(o.x + 9.0, o.y + row0.rect().center().y);
    let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let mut acts = rig.actions(
        &mut doc,
        &mut st,
        vec![egui::Event::PointerMoved(p), btn(p, true)],
    );
    acts.extend(rig.actions(&mut doc, &mut st, vec![btn(p, false)]));
    let toggled = acts
        .iter()
        .any(|a| matches!(a, crate::render::Action::ToggleListItem(0, 0)));
    let activated = acts
        .iter()
        .any(|a| matches!(a, crate::render::Action::Caret(0, _)));
    assert!(toggled, "点复选框应产生 ToggleTask，实际动作 {acts:?}");
    assert!(
        !activated,
        "点复选框不该把条目 0 切进编辑态（产生了 Caret 动作），实际动作 {acts:?}"
    );
}

/// 渲染态（非活动块）的任务项，点复选框应一次就勾选、且不切进编辑态。
/// 与上面那个测试互补：上面 active=0 点的是编辑态复选框，这里让块 0 处于渲染态。
/// 行带的拖/点命中区若盖住复选框，会吞掉点击或抢走它产生 Caret，
/// 表现就是「要点两下才能勾选」——这条测试锁住这个回归。
#[test]
fn rendered_task_checkbox_toggles_in_one_click() {
    let src = "- [ ] 任务条目甲，点在复选框上\n- [ ] 任务条目乙\n\n尾部段落";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    st.active = 2; // 块 0（整个任务列表）处于渲染态
    let (o, g) = rig.galley(&mut doc, &mut st, 0).expect("条目 0 可定位");
    // 渲染态（非活动块）的 galley 原点就在正文左缘（标记由渲染层另画在左侧槽位），
    // 所以复选框在正文左缘再往左约 24..5px 的槽里，取其中 12px 处点击。
    let body_x = o.x + g.pos_from_cursor(egui::text::CCursor::new(0)).left();
    let p = egui::pos2(body_x - 12.0, o.y + g.rect.height() * 0.5);
    let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let mut acts = rig.actions(
        &mut doc,
        &mut st,
        vec![egui::Event::PointerMoved(p), btn(p, true)],
    );
    acts.extend(rig.actions(&mut doc, &mut st, vec![btn(p, false)]));
    let toggled = acts
        .iter()
        .any(|a| matches!(a, crate::render::Action::ToggleListItem(0, 0)));
    let activated = acts
        .iter()
        .any(|a| matches!(a, crate::render::Action::Caret(0, _)));
    assert!(
        toggled,
        "渲染态点复选框应一次产生 ToggleListItem(0,0)，实际动作 {acts:?}"
    );
    assert!(
        !activated,
        "点复选框不该把条目 0 切进编辑态（产生了 Caret 动作），实际动作 {acts:?}"
    );
}

/// 块间留白里按下再拖动：必须能锚定并延伸到落点。
#[test]
fn press_in_gap_then_drag_anchors() {
    let src = "# 标题在上\n\n下面的段落，从标题与段落之间的空白里按下再拖到本段末尾。\n\n第三段。";
    let mut doc = Document::new(src, None);
    let mut rig = Rig::new();
    let mut st = EditorState::default();
    let h = rig.galley(&mut doc, &mut st, 0).expect("标题可定位");
    let p = rig
        .aim(&mut doc, &mut st, 2, usize::MAX)
        .expect("段落末可定位");
    // 标题块与中间空行块之间的真实留白，按块矩形中点取，避免硬编码坐标。
    let title = st
        .last_block_rects
        .iter()
        .find(|(i, ..)| *i == 0)
        .map(|(_, (l, t, r, b))| egui::Rect::from_min_max(egui::pos2(*l, *t), egui::pos2(*r, *b)))
        .expect("标题块应有排版矩形");
    let blank = st
        .last_block_rects
        .iter()
        .find(|(i, ..)| *i == 1)
        .map(|(_, (l, t, r, b))| egui::Rect::from_min_max(egui::pos2(*l, *t), egui::pos2(*r, *b)))
        .expect("标题与段落之间应有空行块");
    let gap = egui::pos2(h.0.x + 10.0, (title.bottom() + blank.top()) * 0.5);
    let sel = rig.drag(&mut doc, &mut st, &[gap, p.0]);
    verify(&doc, sel, (0, 2), "块间留白按下起拖").unwrap_or_else(|e| panic!("{e}"));
}

/// 字符格内偏 `frac` 处的屏幕坐标：`frac > 0.5` 时 `cursor_from_pos` 给出的是
/// 该字**之后**的插入点，正是「按下那个字漏选」的触发姿势。
fn pos_in_char(
    origin: egui::Pos2,
    g: &std::sync::Arc<egui::Galley>,
    ch: usize,
    frac: f32,
) -> egui::Pos2 {
    let l = g.pos_from_cursor(egui::text::CCursor::new(ch)).center();
    let r = g.pos_from_cursor(egui::text::CCursor::new(ch + 1)).center();
    egui::pos2(origin.x + l.x + (r.x - l.x) * frac, origin.y + l.y)
}

/// 逐帧拖动，每帧走 `step` 像素：仿「甩鼠标」——一帧就能跨过整块。每帧步长
/// 越大，指针离开锚块越早，块内那条逐帧上报越没机会跑。
fn drag_flick(
    rig: &mut Rig,
    doc: &mut Document,
    state: &mut EditorState,
    from: egui::Pos2,
    to: egui::Pos2,
    step: f32,
) -> Option<(usize, usize, usize, usize)> {
    let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    rig.frame(
        doc,
        state,
        vec![egui::Event::PointerMoved(from), btn(from, true)],
    );
    for p in path(from, to, step) {
        rig.frame(doc, state, vec![egui::Event::PointerMoved(p)]);
    }
    rig.frame(doc, state, vec![btn(to, false)]);
    state.cross_sel
}

/// 用户反馈：拖拽某段文字时，按下那个字（常是段首字）没被选中，
/// 有时候触发、有时候不触发。
///
/// 触发姿势：在**渲染态段落**（非活动块）上按下，且按下点落在字符格右半边
/// ——`cursor_from_pos` 这时给出的是该字**之后**的插入点；随后鼠标一甩，
/// 一帧里指针就跳到两段之外。块内那条逐帧上报（`CrossDrag`）根本没机会跑，
/// 选区由帧末兜底延伸，锚点若直接用按下时的插入点，按下那个字就漏在选区外。
/// 补正不能只写在 `CrossDrag` 分支里，必须落在兜底/ShiftClick 这些公共路径上。
#[test]
fn flick_drag_from_rendered_block_keeps_pressed_char() {
    let src = "第一段开头在这里，后面还有一点点文字。\n\n\
               第二段中间那段，也有一点点文字而已。\n\n\
               第三段收尾的那一段文字内容。";
    // 段落(0) 空行(1) 段落(2) 空行(3) 段落(4)
    for step in [40.0f32, 60.0, 120.0, 400.0] {
        for frac in [0.2f32, 0.8] {
            for down in [true, false] {
                let mut doc = Document::new(src, None);
                let mut rig = Rig::new();
                let mut st = EditorState {
                    active: 4,
                    ..Default::default()
                };
                for _ in 0..3 {
                    rig.frame(&mut doc, &mut st, vec![]);
                }
                let (o2, g2) = rig.galley(&mut doc, &mut st, 2).expect("第二段可定位");
                let (o4, g4) = rig.galley(&mut doc, &mut st, 4).expect("第三段可定位");
                let n4 = g4.text().chars().count();
                // 按下点在第二段第 4 个字（下标 3）的格子里。
                let (from, to) = if down {
                    (pos_in_char(o2, &g2, 3, frac), char_pos(o4, &g4, n4))
                } else {
                    (pos_in_char(o4, &g4, n4 - 1, frac), char_pos(o2, &g2, 0))
                };
                let sel = drag_flick(&mut rig, &mut doc, &mut st, from, to, step)
                    .expect("甩动拖拽应建立选区");
                let n = norm(sel);
                let want = if down { (2, 3, 4, n4) } else { (2, 0, 4, n4) };
                assert_eq!(
                    n, want,
                    "step={step} frac={frac} down={down}：按下那个字必须进选区，实际 {n:?}"
                );
                let copied = crate::editor::selection::cross_sel_text(&doc, Some(n)).unwrap();
                assert!(
                    if down {
                        copied.starts_with("中间")
                    } else {
                        copied.ends_with("内容。")
                    },
                    "step={step} frac={frac} down={down}：复制文本两头都要含按下那个字，实际 {copied:?}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 用户反馈回归：多行段落拖选偶发漏掉前 1~3 个字 / 前几个字母看似没高亮，
// 拖进段落尾部空格或行尾空白时更容易触发。
// ---------------------------------------------------------------------------

/// `PressHit` 的数学不变式：任何字符格 `cell`、任何终点 `(head_block, head_char)` 下，
/// 同块终点产生的 `[min(anchor, head), max(anchor, head))` 区间恒包含 `cell`。
#[test]
fn press_hit_anchor_always_includes_pressed_cell() {
    for len in [1usize, 2, 8, 40] {
        for cell in 0..len {
            for caret in [cell, (cell + 1).min(len)] {
                let h = crate::editor::PressHit {
                    block: 3,
                    cell,
                    cell_end: (cell + 1).min(len),
                    caret,
                };
                for head in 0..=len {
                    let a = h.anchor(head, len);
                    let lo = a.min(head);
                    let hi = a.max(head);
                    assert!(
                        lo <= cell && cell < hi,
                        "len={len} cell={cell} head={head} 锚点 {a} 漏掉按下字符"
                    );
                }
                // 跨块下方终点：锚取格左界 cell，必包含 cell。
                let a_down = h.anchor_for(4, 0, len);
                assert_eq!(a_down, cell);
                // 跨块上方终点：锚取格右界 cell+1，区间 [head, a) 仍含 cell。
                let a_up = h.anchor_for(2, 999, len);
                assert_eq!(a_up, cell + 1);
            }
        }
    }
}

/// 字符格 `ci`（galley 下标）的视觉中心点是否被 `sel_rects` 里的选区底色覆盖。
fn char_covered_by_rects(rects: &[egui::Rect], o: egui::Pos2, g: &egui::Galley, ci: usize) -> bool {
    let n = g.text().chars().count();
    if ci >= n {
        return false;
    }
    let r0 = g.pos_from_cursor(egui::text::CCursor::new(ci));
    let r1 = g.pos_from_cursor(egui::text::CCursor::new(ci + 1));
    let x0 = r0.center().x.min(r1.center().x);
    let x1 = r0.center().x.max(r1.center().x);
    let cx = o.x
        + if x1 - x0 > 0.5 {
            (x0 + x1) * 0.5
        } else {
            x0 + 1.0
        };
    let cy = o.y + r0.center().y;
    rects.iter().any(|r| r.contains(egui::pos2(cx, cy)))
}

/// 用户的截图场景：从段落首字母 `P` 的格内各处按下，拖到段末 / 行尾空白 / 尾部空格。
/// 无论是否活动块、段落有没有尾部空格，首字母 `Prompt` 必须 100% 进选区、
/// 100% 被高亮底色覆盖，且选区不叠 `line_highlight` 造成某一行颜色更深。
#[test]
fn drag_from_first_char_covers_prompt_visually_with_trailing_spaces() {
    let body = "Prompt Template 是LangChain中的一个概念，接收用户输入，递给LLM的信息即提示词prompt。在应用开发中，固定的提示词限制了模型的灵活性和适用范围。所以，prompt template 是一个模板化的字符串，你可以将变量插入到模板中，从而创建出不同的提示。";
    for (label, tail) in [("plain", ""), ("trail3", "   ")] {
        let src = format!("{body}{tail}\n\n无关尾段让活动块可变");
        for is_active in [false, true] {
            for frac in [0.15f32, 0.45, 0.85] {
                for end_kind in 0..3 {
                    let mut doc = Document::new(&src, None);
                    let mut rig = Rig::new();
                    let mut st = EditorState {
                        active: if is_active { 0 } else { 2 },
                        ..Default::default()
                    };
                    for _ in 0..2 {
                        rig.frame(&mut doc, &mut st, vec![]);
                    }
                    let (o, g) = rig.galley(&mut doc, &mut st, 0).expect("段落可定位");
                    let plain_len = doc.blocks[0].plain().chars().count();
                    let from = pos_in_char(o, &g, 0, frac);
                    let to = match end_kind {
                        0 => char_pos(o, &g, plain_len.min(g.text().chars().count())),
                        1 => {
                            let lr = g.rows.last().unwrap();
                            egui::pos2(
                                o.x + lr.pos.x + lr.size.x + 30.0,
                                o.y + lr.pos.y + lr.size.y * 0.5,
                            )
                        }
                        _ => char_pos(
                            o,
                            &g,
                            plain_len.saturating_sub(2).min(g.text().chars().count()),
                        ),
                    };
                    let sel = drag_flick(&mut rig, &mut doc, &mut st, from, to, 5.0)
                        .unwrap_or_else(|| panic!("{label} active={is_active} frac={frac} end={end_kind} 拖选应建立选区"));
                    let n = norm(sel);
                    let copied =
                        crate::editor::selection::cross_sel_text(&doc, Some(n)).unwrap_or_default();
                    assert_eq!(
                        n.0, 0,
                        "{label} active={is_active} frac={frac} end={end_kind} 起点块错: {n:?}"
                    );
                    assert_eq!(
                        n.1, 0,
                        "{label} active={is_active} frac={frac} end={end_kind} 漏掉段首字符: {n:?}"
                    );
                    assert!(
                        copied.starts_with("Prompt Template"),
                        "{label} active={is_active} frac={frac} end={end_kind} 复制文本开头不对: {copied:?}"
                    );
                    if end_kind != 2 {
                        assert!(
                            copied.trim_end().ends_with('。'),
                            "{label} active={is_active} frac={frac} end={end_kind} 段末未选到: {copied:?}"
                        );
                    }
                    let plain_chars: Vec<char> = doc.blocks[0].plain().chars().collect();
                    let sel_slice: String = plain_chars[n.1.min(plain_len)..n.3.min(plain_len)]
                        .iter()
                        .collect();
                    assert_eq!(
                        copied, sel_slice,
                        "{label} active={is_active} 逻辑选区与 cross_sel 字符区间必须逐字一致"
                    );

                    // 视觉层：逻辑选区内每一个非空白字（含 Prompt Template 全部字母）
                    // 下方都必须铺了选区底色——一个都不能漏。
                    let rects = rig.sel_rects(&mut doc, &mut st);
                    for ci in n.1.min(plain_len)..n.3.min(plain_len) {
                        if plain_chars[ci].is_whitespace() {
                            continue;
                        }
                        assert!(
                            char_covered_by_rects(&rects, o, &g, ci),
                            "{label} active={is_active} frac={frac} end={end_kind} 字符 {:?}({ci}) 下方没有选区高亮矩形",
                            plain_chars[ci]
                        );
                    }
                    // 当前行高亮不能叠在选区上面把某一行染成另一种蓝。
                    let lh_rects =
                        rig.sel_rects_color(&mut doc, &mut st, rig.theme.line_highlight());
                    for lr in &lh_rects {
                        assert!(
                            !rects.iter().any(|sr| sr.intersects(*lr)),
                            "line_highlight {lr:?} 叠在了选区高亮上"
                        );
                    }
                    // 最后一行的选区右缘必须停在「该行最后一个被选中字符」的右边界，
                    // 不能甩到行带右缘（约 755px）之外把后面几百像素空白都涂蓝。
                    let lr = g.rows.last().unwrap();
                    let last_row_mid_y = o.y + lr.pos.y + lr.size.y * 0.5;
                    // 最后一行选区覆盖的字符下标上限（plain 与 galley 此处逐字一致）。
                    let last_hi = if n.1 > 0 {
                        n.1.min(plain_len)
                    } else {
                        n.3.min(plain_len)
                    };
                    let hi_buf = last_hi.min(g.text().chars().count());
                    let expected_last_right =
                        o.x + g.pos_from_cursor(egui::text::CCursor::new(hi_buf)).left();
                    let max_last_right = rects
                        .iter()
                        .filter(|r| r.contains(egui::pos2(o.x + 2.0, last_row_mid_y)))
                        .map(|r| r.right())
                        .fold(f32::NEG_INFINITY, f32::max);
                    if last_hi >= plain_len - 1 || end_kind == 1 {
                        assert!(
                            max_last_right <= expected_last_right + 2.0,
                            "{label} active={is_active} 最后一行底色右缘 {max_last_right} 超出最后选中字右界 {expected_last_right}"
                        );
                    }
                }
            }
        }
    }
}

/// 按下首字右半边，稍微往右拖进下一个字左半边（插入点曾与 caret 相同）：
/// 修复前会产生零长度选区 (0,1,0,1) 把 `P` 漏掉。
#[test]
fn short_drag_from_right_half_of_first_char_selects_it() {
    let src = "Prompt Template 是一个模板化的字符串，用于测试短距离拖选。\n\n第二段";
    for is_active in [false, true] {
        let mut doc = Document::new(src, None);
        let mut rig = Rig::new();
        let mut st = EditorState {
            active: if is_active { 0 } else { 1 },
            ..Default::default()
        };
        for _ in 0..2 {
            rig.frame(&mut doc, &mut st, vec![]);
        }
        let (o, g) = rig.galley(&mut doc, &mut st, 0).unwrap();
        // 按下 `P`（index 0）的 0.8 处，终点落在 `r`（index 1）的 0.3 处——
        // 该处 cursor_from_pos 插入点恰好仍是 1（与按下 caret 相同）。
        let from = pos_in_char(o, &g, 0, 0.8);
        let end = pos_in_char(o, &g, 1, 0.3);
        // 先向右多走一段跨过拖拽阈值，再落回终点，保证不被当成单击。
        let mid = egui::pos2(from.x + 18.0, from.y);
        let way = [from, mid, end];
        let sel = rig.drag(&mut doc, &mut st, &way).expect("应产生选区");
        let n = norm(sel);
        assert!(
            n.1 == 0 && n.3 >= 1,
            "active={is_active} 首字 P 应被选中，实际 {n:?}"
        );
        assert!(
            cross_sel_text_starts(&doc, sel, "P"),
            "active={is_active} 复制应以 P 开头"
        );
        let rects = rig.sel_rects(&mut doc, &mut st);
        assert!(
            char_covered_by_rects(&rects, o, &g, 0),
            "首字 P 下方应有高亮"
        );
    }
}

fn cross_sel_text_starts(doc: &Document, sel: (usize, usize, usize, usize), prefix: &str) -> bool {
    crate::editor::selection::cross_sel_text(doc, Some(sel))
        .unwrap_or_default()
        .starts_with(prefix)
}

/// 起拖后反向折返：先往右拖出一段、再拖回按下点左侧、再拖向右侧，
/// 按下的那个字在整个过程中始终留在选区内。
#[test]
fn reversal_drag_never_drops_pressed_char() {
    let src = "Prompt Template 是 LangChain 中的一个概念，测试往返拖选不会漏掉按下的字。\n\n尾段";
    for press_idx in [1usize, 4, 7] {
        for is_active in [false, true] {
            let mut doc = Document::new(src, None);
            let mut rig = Rig::new();
            let mut st = EditorState {
                active: if is_active { 0 } else { 2 },
                ..Default::default()
            };
            for _ in 0..2 {
                rig.frame(&mut doc, &mut st, vec![]);
            }
            let (o, g) = rig.galley(&mut doc, &mut st, 0).unwrap();
            let press_p = pos_in_char(o, &g, press_idx, 0.5);
            let right_p = char_pos(o, &g, 22);
            let left_p = char_pos(o, &g, 0);
            let right2_p = char_pos(o, &g, 30);
            // 按下 → 右拖 → 折返拖回左端 → 再右拖超过按点，全程不松鼠标。
            let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            rig.frame(
                &mut doc,
                &mut st,
                vec![egui::Event::PointerMoved(press_p), btn(press_p, true)],
            );
            for seg in [(press_p, right_p), (right_p, left_p), (left_p, right2_p)] {
                for p in path(seg.0, seg.1, 8.0) {
                    rig.frame(&mut doc, &mut st, vec![egui::Event::PointerMoved(p)]);
                    let sel = st.cross_sel.expect("拖动中应有跨块选区");
                    let (s, sc, _e, ec) = if (sel.0, sel.1) <= (sel.2, sel.3) {
                        (sel.0, sel.1, sel.2, sel.3)
                    } else {
                        (sel.2, sel.3, sel.0, sel.1)
                    };
                    assert_eq!(s, 0);
                    assert!(
                        sc <= press_idx && press_idx < ec,
                        "press_idx={press_idx} is_active={is_active} 折返途中按点字符漏选：{sel:?}"
                    );
                }
            }
            rig.frame(&mut doc, &mut st, vec![btn(right2_p, false)]);
        }
    }
}
