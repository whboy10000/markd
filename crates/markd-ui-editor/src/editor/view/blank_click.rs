//! 编辑区空白点击：几何判定（点空白 / 点未点亮空行 / 右键菜单）与落光标逻辑。
//!
//! 判定完全绕开 egui 的事命中测试，只看本帧指针与块矩形，因此即使 ScrollArea
//! 或悬浮滚动条吃掉了点击事件，编辑区空白处仍然能稳定落光标。

use super::super::*;

pub(in crate::editor) struct BlankHit {
    pub pointer: Option<egui::Pos2>,
    pub primary_clicked: bool,
    pub blank_pos: Option<egui::Pos2>,
    pub blank_block: Option<usize>,
    pub blank_clicked: bool,
    pub double_clicked: bool,
    pub right_click_pos: Option<egui::Pos2>,
}

/// 计算本帧的空白点击落点与右键落点（不修改任何状态）。
pub(in crate::editor) fn detect_blank_hit(
    ui: &egui::Ui,
    ctx: &egui::Context,
    state: &EditorState,
    doc: &Document,
    block_rects: &[(usize, egui::Rect)],
    bg: &egui::Response,
    vbar: bool,
    scrollbar_alpha: f32,
    scroll_inner: egui::Rect,
) -> BlankHit {
    // 空白点击判定：不依赖哪个控件抢到这次点击，直接看指针落点。
    // 条件：在编辑区范围内、不在任何块（含块里的链接/按钮）上、且事件归属
    // 编辑区这一层（弹窗/对话框盖在上面时不算）。滚动条那一条也要排除。
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    let primary_clicked = ctx.input(|i| i.pointer.primary_clicked());
    // 双击判定在松开帧返回；用于「点击块间无空行的间隙自动插入一行」。
    let double_clicked = ctx.input(|i| {
        i.pointer
            .button_double_clicked(egui::PointerButton::Primary)
    });
    // 代码组语言按钮等控件自带右键菜单时，会在本帧块渲染阶段写入这个位置；
    // 通用编辑区右键菜单必须让位，不能再同时弹出。
    let ctx_menu_suppressed_at = markd_ui_shared::take_editor_context_menu_suppress(ctx);
    // 悬浮层（角落跳转按钮）覆盖的区域：几何判定要避开，避免「点按钮」同时被当成点正文空白。
    let guard = state.pointer_guard;
    let on_guard = |p: egui::Pos2| guard.is_some_and(|g| g.contains(p));
    // 块拖拽层正在占用指针（按手柄 / 拖动 / 松手落点这一帧）：空白点击与
    // 空白右键都不应触发，否则松手瞬间会把光标甩到拖动中的块上或弹出菜单。
    let block_drag_guard = state.block_drag.blocks_pointer(pointer);
    let bar_zone = if vbar && scrollbar_alpha > 0.0 {
        scroll_bar_zone(ui, scroll_inner)
    } else {
        egui::Rect::NOTHING
    };
    let blank_pos = pointer.filter(|p| {
        ui.max_rect().contains(*p)
            && !on_guard(*p)
            && !block_drag_guard
            && !bar_zone.contains(*p)
            && !block_rects.iter().any(|(_, r)| r.contains(*p))
            && ctx
                .layer_id_at(*p)
                .is_none_or(|layer| layer == ui.layer_id())
    });
    // 纯 Markdown 分隔空行（源文件里的空行，不是回车新建、也不是文末续写空行）：
    // 它只是排版留白，单击不应点亮/落光标；只有双击才允许把它转成可编辑空行。
    let separator_blank = |i: usize| {
        matches!(doc.blocks.get(i), Some(Block::Blank { .. }))
            && !state.enter_blanks.contains(&i)
            && doc.blocks.len() > 1
            && i + 1 < doc.blocks.len()
    };
    // 已存在但还没被点亮的空行（Block::Blank）：它没有编辑控件，点击矩形内部
    // 同样不能吞掉事件。按空白处理并激活这一行本身，而不是甩到文档最后。
    // 纯分隔空行单击保持无反应（避免标题上方莫名出现光标），双击才点亮。
    let blank_block_pos = pointer
        .filter(|p| {
            ui.max_rect().contains(*p)
                && !on_guard(*p)
                && !block_drag_guard
                && !bar_zone.contains(*p)
                && ctx
                    .layer_id_at(*p)
                    .is_none_or(|layer| layer == ui.layer_id())
        })
        .and_then(|p| {
            block_rects
                .iter()
                .find(|(i, r)| {
                    doc.blocks
                        .get(*i)
                        .is_some_and(|b| matches!(b, Block::Blank { .. }))
                        && r.contains(p)
                        && (!separator_blank(*i) || double_clicked)
                })
                .map(|(i, _)| *i)
        });
    // bg 是兜底：极端情况下拿不到指针坐标，但底层热区仍然命中了。
    // bg 是整块编辑区的兜底热区：点在代码块功能栏/分隔线/列表圆点等块内留白时，
    // 没有具体控件消费点击，bg 就会命中。这类点击必须排除，否则会被当成
    // 「点空白」把光标甩到文档末尾（用户反馈的「代码块里没法写代码」）。
    let bg_blank = bg.clicked()
        && !block_drag_guard
        && pointer.is_none_or(|p| !block_rects.iter().any(|(_, r)| r.contains(p)));
    let blank_clicked =
        (primary_clicked && (blank_pos.is_some() || blank_block_pos.is_some())) || bg_blank;
    let right_click_pos = pointer.filter(|p| {
        (ui.max_rect().contains(*p) || ui.clip_rect().contains(*p))
            && !on_guard(*p)
            && !block_drag_guard
            && !bar_zone.contains(*p)
            && !ctx_menu_suppressed_at.is_some_and(|s| (s - *p).length_sq() < 9.0)
            && ctx
                .layer_id_at(*p)
                .is_none_or(|layer| layer == ui.layer_id())
    });

    BlankHit {
        pointer,
        primary_clicked,
        blank_pos,
        blank_block: blank_block_pos,
        blank_clicked,
        double_clicked,
        right_click_pos,
    }
}

/// 点在编辑区空白或未点亮空行时：按落点就近激活、插入或复用空段落，并把光标放过去。
pub(in crate::editor) fn apply_blank_click(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    block_rects: &[(usize, egui::Rect)],
    hit: &BlankHit,
    tab_key: u64,
) {
    if state.read_only {
        // 阅读视图 / 弹窗只读态：点空白不落光标、不插入空段落，保持文档完全不变。
        return;
    }
    let BlankHit {
        pointer,
        blank_pos,
        blank_block: blank_block_pos,
        blank_clicked,
        double_clicked,
        ..
    } = *hit;
    if blank_clicked {
        // 纯 Markdown 分隔空行：只作排版留白，单击不响应，双击才可点亮编辑。
        let separator_blank = |i: usize| {
            matches!(doc.blocks.get(i), Some(Block::Blank { .. }))
                && !state.enter_blanks.contains(&i)
                && doc.blocks.len() > 1
                && i + 1 < doc.blocks.len()
        };
        // 可复用的空行：已有 Blank 块 / 空段落，不需要再插一块。
        let reusable_empty = |blocks: &[Block], i: usize| {
            matches!(blocks.get(i), Some(Block::Blank { .. }))
                || matches!(
                    blocks.get(i),
                    Some(Block::Paragraph { content, .. }) if content.is_empty()
                )
        };
        // 能在本次点击里直接点亮的空行：分隔空行只在双击时放行。
        let activatable_empty =
            |i: usize| reusable_empty(&doc.blocks, i) && (!separator_blank(i) || double_clicked);
        let mut target: Option<usize> = blank_block_pos;
        let mut insert_after: Option<usize> = None;
        let mut prefer_start = false;
        if target.is_none()
            && let Some(p) = blank_pos.or(pointer)
        {
            // ① 指针竖直落在某个块的行高内、只是横向在页边距：直接激活该块。
            if let Some((i, _)) = block_rects
                .iter()
                .find(|(_, r)| p.y >= r.top() && p.y <= r.bottom())
            {
                target = Some(*i);
            } else {
                let above = block_rects
                    .iter()
                    .filter(|(_, r)| r.bottom() <= p.y)
                    .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()));
                let below = block_rects
                    .iter()
                    .filter(|(_, r)| r.top() >= p.y)
                    .min_by(|a, b| a.1.top().total_cmp(&b.1.top()));
                // ② 空档紧邻已有的空行（例如标题与空行之间那几像素行距）：
                // 直接点亮那一行，光标就出现在两块中间，不额外插空块。
                let blank_near = match (above, below) {
                    (Some(a), Some(b)) => {
                        if activatable_empty(a.0) && activatable_empty(b.0) {
                            if p.y - a.1.bottom() <= b.1.top() - p.y {
                                Some(a.0)
                            } else {
                                Some(b.0)
                            }
                        } else if activatable_empty(a.0) {
                            Some(a.0)
                        } else if activatable_empty(b.0) {
                            Some(b.0)
                        } else {
                            None
                        }
                    }
                    (Some(a), None) if activatable_empty(a.0) => Some(a.0),
                    (None, Some(b)) if activatable_empty(b.0) => Some(b.0),
                    _ => None,
                };
                if let Some(i) = blank_near {
                    target = Some(i);
                } else if let (Some((ai, ar)), Some((bi, br))) = (above, below)
                    && *bi == *ai + 1
                    && p.x >= ar.left().min(br.left())
                    && p.x <= ar.right().max(br.right())
                {
                    // ③ 正文内容列内、两块之间没有空行的竖直间隙（例如代码块紧接
                    // 标题）：单击不能把光标落进下一块（否则光标紧贴标题，按回车
                    // 才会在标题上方补空行）；只有双击该间隙才自动插入一行空段落。
                    // 点横向页边（块矩形左右之外）时不算竖直间隙，仍走下方最近块
                    // 兜底，右侧空白点击照常可用。
                    if double_clicked {
                        insert_after = Some(*ai);
                    } else {
                        // 单击间隙：不激活、不移动光标，保持原状。
                        return;
                    }
                } else if let Some((bi, br)) = below {
                    // ④ 其余空档（首块上方留白、页边空白、非相邻块）：
                    // 不再插空段落把下面整行顶下去，直接把光标落到最近的块里。
                    // 离上一块底边更近则落到上一块末尾，否则落到下一块行首。
                    let above_closer =
                        above.is_some_and(|(_, ar)| p.y - ar.bottom() < br.top() - p.y);
                    if above_closer && let Some((ai, _)) = above {
                        target = Some(*ai);
                    } else {
                        target = Some(*bi);
                        prefer_start = true;
                    }
                } else if let Some((ai, _)) = above {
                    // ⑤ 正文下方空白：在最后一块之后补一个空段落，
                    // 让编辑区域（空行 + 光标）立即出现，而不是把光标甩回旧块末尾。
                    insert_after = Some(*ai);
                } else if !doc.blocks.is_empty() {
                    // 编辑区里一块都没有时退回到最后一块。
                    target = Some(doc.blocks.len() - 1);
                }
            }
        }
        state.editor_clicked = true;
        let mut inserted = false;
        if let Some(ai) = insert_after {
            doc.record();
            doc.insert_block_after(ai, "");
            state.note_block_inserted(ai + 1);
            target = Some(ai + 1);
            inserted = true;
        }
        let target = target.unwrap_or_else(|| doc.blocks.len().saturating_sub(1));
        // 空行/新插入的段落/上方空档落点从行首开始；旧块兜底仍放到末尾方便继续写。
        let caret = if inserted || prefer_start || reusable_empty(&doc.blocks, target) {
            0
        } else {
            doc.blocks
                .get(target)
                .map(|b| block_buffer(b).chars().count())
                .unwrap_or(0)
        };
        state.active = target;
        // 点击已有 Markdown 分隔空行时，把它按「完整段落空行」排版（与回车新建的
        // 空段落同一口径），否则 9px 的紧凑占位里画不下一整行光标：光标会溢出到
        // 上下两块之间，输入第一个字后空行变成普通段落、整块突然撑开，光标和下方
        // 内容一起跳一截。点亮即展开，光标落在正常段落行中心，落字时版式不变。
        // 仅已有空行需要点亮即展开；文末点击新插入的空段落保持紧凑占位，
        // 紧贴最后一块后面，既能把光标放进去，又不会把新行撑出视口。
        if !inserted && matches!(doc.blocks.get(target), Some(Block::Blank { .. })) {
            state.enter_blanks.insert(target);
        }
        if inserted {
            state.blank_marker = Some(target);
        }
        state.focus_req = Some(target);
        state.caret_req = Some((target, caret));
        state.last_cursor = caret;
        state.sel = None;
        state.last_sel = None;
        state.pending_caret = None;
        // 注意：这里今天不再主动请求滚动。点击正文下方空白时，新空段紧贴在
        // 最后一块后面，原本就落在点击位置附近；再调 `scroll_to_rect` 把整行
        // 9px 空行完整塞进视口，会让上方段落整体上移一截（用户反馈的
        // 「点文字下方，上面的段落往上跑一下」）。光标所在行首已经可见，
        // 保持视口不动即可。
        // 立即把焦点设过去，不等下一帧的 TextEdit 重新请求：
        // 中间任何一帧都不会出现「没有光标」的空窗。
        ctx.memory_mut(|m| m.request_focus(Id::unique(("block_edit", tab_key, target))));
        state.clicked = true;
        // 空白点击：清除跨块选区（拖选才产生它）
        state.cross_sel = None;
        ctx.request_repaint();
        trace_blank(
            &blank_pos,
            &format!(
                "block {target} caret {caret} inserted={inserted} (blocks={})",
                doc.blocks.len()
            ),
        );
    }
}
