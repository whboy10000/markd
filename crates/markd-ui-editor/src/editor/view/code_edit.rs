//! 代码类活动块的编辑态：普通代码块、YAML Front Matter、代码组标签页。
//!
//! 与普通文本块共用活动块编辑的入口，但有自己的面板盒子与功能栏（语言下拉、
//! 复制/删除/折叠、代码组增删标签与自动换行开关），因此单独成模块，只在
//! [`show_code_edit`] 中回传本帧的 TextEdit 结果与需要写回/切换的状态。

use super::super::*;
use super::show_caretless_text_edit;
use std::sync::Arc;

pub(in crate::editor) fn is_code_edit(kind: &EditKind) -> bool {
    matches!(
        kind,
        EditKind::Code { .. } | EditKind::FrontMatter | EditKind::CodeGroup { .. }
    )
}

pub(in crate::editor) struct CodeEditArgs<'a, F>
where
    F: FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> Arc<egui::Galley>,
{
    pub ui: &'a mut egui::Ui,
    pub ctx: &'a egui::Context,
    pub theme: &'a Theme,
    pub actions: &'a mut Vec<Action>,
    pub state: &'a mut EditorState,
    pub edit_kind: &'a EditKind,
    pub active_buf: &'a mut String,
    pub code_layouter: &'a mut F,
    pub code_no_wrap: bool,
    pub code_content_w: f32,
    pub rows: usize,
    pub idx: usize,
    pub tab_key: u64,
    pub block_count: usize,
    pub id: Id,
    pub page_w: f32,
    pub cursor_idx: usize,
    pub selection: Option<(usize, usize)>,
    pub new_active: Option<usize>,
    pub lang_change: Option<String>,
    pub group_tab_switch: Option<usize>,
    pub group_lang_change: Option<String>,
    pub group_add_tab: bool,
    pub group_remove_tab: bool,
}

pub(in crate::editor) struct CodeEditOut {
    pub out: egui::text_edit::TextEditOutput,
    pub row_resp: egui::Response,
    pub code_scroll: Option<(egui::Rect, Option<f32>)>,
    pub cursor_idx: usize,
    pub selection: Option<(usize, usize)>,
    pub new_active: Option<usize>,
    pub lang_change: Option<String>,
    pub group_tab_switch: Option<usize>,
    pub group_lang_change: Option<String>,
    pub group_add_tab: bool,
    pub group_remove_tab: bool,
}

#[allow(clippy::too_many_arguments)]
fn build_code_te<'a, F>(
    active_buf: &'a mut String,
    edit_kind: &EditKind,
    id: Id,
    rows: usize,
    page_w: f32,
    code_no_wrap: bool,
    code_content_w: f32,
    theme: &Theme,
    code_layouter: &'a mut F,
) -> TextEdit<'a>
where
    F: FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> Arc<egui::Galley>,
{
    let mut te = TextEdit::multiline(&mut *active_buf)
        .id(id)
        .desired_rows(rows)
        .desired_width(page_w)
        // 代码类编辑框自己消费 Tab / Shift+Tab 做缩进：告诉 egui 不要因 Tab
        // 把焦点移到下一个控件（键事件在 show_editor 里已提前摘掉，TextEdit
        // 不会自己插入制表符）。
        .event_filter(egui::EventFilter {
            tab: true,
            ..Default::default()
        });
    te = match edit_kind {
        EditKind::Code { .. } => {
            let base_w = (page_w - 24.0 - render::CODE_GUTTER_W).max(80.0);
            let w = if code_no_wrap && code_content_w > base_w {
                code_content_w + 8.0
            } else {
                base_w
            };
            te.font(egui::FontId::new(
                theme.code_font_size(),
                egui::FontFamily::Name("markd-code-block".into()),
            ))
            .text_color(theme.text)
            .layouter(code_layouter)
            .desired_width(w)
            .frame(egui::Frame::NONE)
            // 正文紧贴代码面板左侧边框，不再叠加 TextEdit 默认内边距。
            .margin(egui::Margin::ZERO)
        }
        EditKind::FrontMatter => te
            .font(egui::FontId::new(
                theme.code_font_size(),
                egui::FontFamily::Monospace,
            ))
            .text_color(theme.text)
            .layouter(code_layouter)
            .desired_width((page_w - 24.0).max(80.0))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO),
        EditKind::CodeGroup { .. } => {
            let base_w = (page_w - 24.0 - render::CODE_GUTTER_W).max(80.0);
            let w = if code_no_wrap && code_content_w > base_w {
                code_content_w + 8.0
            } else {
                base_w
            };
            te.font(egui::FontId::new(
                theme.code_font_size(),
                egui::FontFamily::Name("markd-code-group".into()),
            ))
            .text_color(theme.text)
            .layouter(code_layouter)
            .desired_width(w)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
        }
        _ => unreachable!("show_code_edit 只处理代码类编辑块"),
    };
    te
}

pub(in crate::editor) fn show_code_edit<F>(args: CodeEditArgs<'_, F>) -> CodeEditOut
where
    F: FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> Arc<egui::Galley>,
{
    let CodeEditArgs {
        ui,
        ctx,
        theme,
        actions,
        state,
        edit_kind,
        active_buf,
        code_layouter,
        code_no_wrap,
        code_content_w,
        rows,
        idx,
        tab_key,
        block_count,
        id,
        page_w,
        mut cursor_idx,
        mut selection,
        mut new_active,
        mut lang_change,
        mut group_tab_switch,
        mut group_lang_change,
        mut group_add_tab,
        mut group_remove_tab,
    } = args;
    let show_ln = render::code_prefs(ctx).show_line_numbers;
    let show_toolbar = render::code_prefs(ctx).show_toolbar;
    let shadow_scale = render::code_prefs(ctx).shadow_scale;
    let mut code_scroll: Option<(egui::Rect, Option<f32>)> = None;
    let (out, row_resp) = if let EditKind::Code { lang, quote } = &edit_kind {
        let quote_level = *quote;
        let mut copied = false;
        // 功能栏矩形与「是否点了功能栏控件」：点按钮/下拉时不抢焦点，
        // 点功能栏空白处仍然把焦点交还给代码编辑框。
        let mut header_rect = egui::Rect::NOTHING;
        let mut header_clicked = false;
        // 引用内的代码块：左侧留出缩进 + 竖线位置，
        // 编辑时也保持引用竖线，与渲染态一致。
        let hr = ui.horizontal(|ui| {
            if quote_level > 0 {
                ui.add_space(render::quote_indent(quote_level) + 11.0);
            }
            // 外层横向布局会传染给面板内容，显式回到纵向。
            let fr = ui
                .vertical(|ui| {
                    render::code_panel_shell(
                        ui,
                        theme,
                        ui.make_persistent_id(("code_shell_hover", idx)),
                        shadow_scale,
                        |ui| {
                            // 网页同款工作台功能栏（语言搜索 / 行数 meta / 行号 / 复制 / 删除 / 折叠 / 设置）。
                            let bar =
                                render::code_bar(ui, theme, idx, lang, active_buf, false, actions);
                            header_rect = bar.header_rect;
                            header_clicked |= bar.header_clicked;
                            if bar.copied {
                                copied = true;
                            }
                            if bar.fold_clicked {
                                // 折叠的是活动块：把它让给相邻块，立即退出编辑态看到折叠效果。
                                new_active = Some(if idx + 1 < block_count {
                                    idx + 1
                                } else {
                                    idx.saturating_sub(1)
                                });
                            }
                            if bar.delete_clicked {
                                new_active = Some(idx);
                            }
                            let te = build_code_te(
                                active_buf,
                                edit_kind,
                                id,
                                rows,
                                page_w,
                                code_no_wrap,
                                code_content_w,
                                theme,
                                code_layouter,
                            );
                            let prefs = render::code_prefs(ctx);
                            let marks = prefs.marks.get(&idx).cloned().unwrap_or_default();
                            // 独立代码块功能栏开启时不再占顶部 44px；收起功能栏时才在最小控制簇下留 5px。
                            if !show_toolbar {
                                ui.add_space(5.0);
                            }
                            let mut te_out: Option<egui::text_edit::TextEditOutput> = None;
                            let left_pad = 8;
                            let card = render::code_inner_card(
                                ui,
                                theme,
                                egui::Margin {
                                    left: left_pad,
                                    right: 14,
                                    top: render::frames::CODE_CARD_PAD_Y as i8,
                                    bottom: render::frames::CODE_CARD_PAD_Y as i8,
                                },
                                |ui| {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        // 行号栏宽度恒定占位：关闭行号时也保留同样宽度，切换时正文不横移。
                                        ui.add_space(render::CODE_GUTTER_W);
                                        ui.vertical(|ui| {
                                            let out = if state.code_wrap {
                                                show_caretless_text_edit(ui, te)
                                            } else {
                                                ui.scope(|ui| {
                                                    render::apply_code_scroll_style(ui, theme);
                                                    let sc = egui::ScrollArea::horizontal()
                                                        .id_salt(("code_scroll_edit", tab_key, idx))
                                                        .auto_shrink([false, true])
                                                        .show(ui, |ui| {
                                                            show_caretless_text_edit(ui, te)
                                                        });
                                                    let has_hscroll = sc.content_size.x
                                                        > sc.inner_rect.width() + 0.5;
                                                    let clip =
                                                        sc.inner_rect.intersect(ui.clip_rect());
                                                    code_scroll = Some((
                                                        clip,
                                                        has_hscroll
                                                            .then_some(sc.inner_rect.bottom()),
                                                    ));
                                                    sc.inner
                                                })
                                                .inner
                                            };
                                            te_out = Some(out);
                                        });
                                    });
                                },
                            );
                            let code_card_rect = card.response.rect;
                            if let Some(out) = te_out {
                                let lines = active_buf.lines().count().max(1);
                                let gutter_body = egui::Rect::from_min_max(
                                    egui::pos2(
                                        code_card_rect.left() + 2.0,
                                        code_card_rect.top() + 8.0,
                                    ),
                                    egui::pos2(
                                        code_card_rect.left() + 2.0 + render::CODE_GUTTER_W,
                                        code_card_rect.bottom() - 8.0,
                                    ),
                                );
                                let line_h = theme.code_line_height();
                                if show_ln {
                                    let _ = render::paint_code_gutter(
                                        ui,
                                        &ui.painter().clone(),
                                        theme,
                                        idx,
                                        lines,
                                        gutter_body,
                                        line_h,
                                        &marks,
                                        actions,
                                    );
                                } else {
                                    render::paint_code_gutter_divider(
                                        &ui.painter().clone(),
                                        theme,
                                        gutter_body,
                                    );
                                }
                                out
                            } else {
                                unreachable!()
                            }
                        },
                    )
                })
                .inner;
            if quote_level > 0 {
                // 竖线高度跟随整个代码面板（含功能栏），
                // 连续引用时用帧末的补接逻辑连成一条。
                let rect = fr.response.rect;
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(rect.left() - 11.0, rect.top()),
                        egui::pos2(rect.left() - 8.0, rect.bottom()),
                    ),
                    1.0,
                    theme.accent,
                );
            }
            fr
        });
        let fr = hr.inner;
        // 独立代码块悬浮操作盒（第一行右上角）与语言按钮：
        // 默认隐藏，鼠标移到盒子右上角 / 右下角时才浮现；单行代码时两者并成同一行。
        // 浮层若选中了新语言，走和功能栏一样的 `lang_change` 出口写回围栏。
        let overlay = render::code_block_overlay(
            ui,
            theme,
            idx,
            lang,
            active_buf,
            state.folded.contains(&idx),
            fr.response.rect,
            true,
            true,
            actions,
        );
        header_clicked |= overlay.header_clicked;
        header_rect = header_rect.union(overlay.header_rect);
        if overlay.copied {
            copied = true;
        }
        if overlay.fold_clicked {
            new_active = Some(if idx + 1 < block_count {
                idx + 1
            } else {
                idx.saturating_sub(1)
            });
        }
        if overlay.delete_clicked {
            new_active = Some(idx);
        }
        if let Some(l) = overlay.new_lang {
            lang_change = Some(l);
        }
        let float_lang_visible = overlay.lang_visible;
        let float_lang_rect = overlay.lang_rect;
        let float_act_visible = overlay.act_visible;
        let float_act_rect = overlay.act_rect;
        if copied {
            let html = crate::export::source_html(&active_buf);
            crate::clipboard::copy_rich(ctx, &active_buf, &html);
            actions.push(Action::Notify("复制成功".to_string()));
        }
        // 整块矩形（左侧引用缩进 + 功能栏 + 代码区）：
        // 1) 用作 block_rects，点在这些留白上不算「点空白」，
        //    否则空白点会把光标甩到文档末尾（看起来像代码块不能编辑）；
        // 2) 点在代码区（功能栏以下）时聚焦代码编辑框，并把光标放到点击处。
        let code_row = hr.response.union(fr.response);
        let popup_open = egui::Popup::is_any_open(ui.ctx()) || render::code_popover_open(ui.ctx());
        let te_rect = fr.inner.response.response.rect;
        if let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_clicked())
            && code_row.rect.contains(p)
            // TextEdit 自己的点击交给它处理；只接管它没覆盖到的留白。
            && !te_rect.contains(p)
            // 点在悬浮操作盒 / 语言按钮上（哪怕浮层刚收起）也不能把焦点/光标塞回正文。
            && !(float_lang_visible && float_lang_rect.expand(2.0).contains(p))
            && !(float_act_visible && float_act_rect.expand(2.0).contains(p))
            && !(header_rect.contains(p) && (header_clicked || popup_open))
            // 非换行时的横向滚动条不属于编辑区：拖滚动条/点滑块
            // 不能顺带把焦点和光标拽到代码里。
            && !code_scroll.is_some_and(|(_, bar)| {
                bar.is_some_and(|bt| p.y >= bt)
            })
            // 弹层盖在代码块上方时，点击归弹层所有，
            // 不能被这里当成代码区留白抢走焦点。
            && render::pointer_on_ui_layer(ui, p)
        {
            let had_focus = fr.inner.response.response.has_focus();
            fr.inner.response.response.request_focus();
            // 点击处在代码区才按点击位置放光标；功能栏空白保持原光标。
            if !had_focus && !header_rect.contains(p) {
                let ci = fr
                    .inner
                    .galley
                    .cursor_from_pos(p - fr.inner.galley_pos)
                    .index
                    .0;
                let pos = ci.min(active_buf.chars().count());
                let mut ts = fr.inner.state.clone();
                ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(pos),
                )));
                ts.store(ui.ctx(), id);
                cursor_idx = pos;
                selection = None;
            }
        }
        (fr.inner, code_row)
    } else if let EditKind::FrontMatter = &edit_kind {
        // Front Matter 编辑态：与代码块同款常驻功能栏
        //（左侧标签用主题强调色，右侧复制 / 删除 / 折叠）+ 分隔线
        // + yaml 编辑区，占满整行。渲染态的「悬浮按钮 + 占位输入框」
        // 保持不变，两者各自独立。
        let mut copied = false;
        let mut header_rect = egui::Rect::NOTHING;
        let mut header_clicked = false;
        let te = build_code_te(
            active_buf,
            edit_kind,
            id,
            rows,
            page_w,
            code_no_wrap,
            code_content_w,
            theme,
            code_layouter,
        );
        let fr = ui.vertical(|ui| {
            ui.set_min_width(ui.available_width());
            render::code_panel_shell(
                ui,
                theme,
                ui.make_persistent_id(("code_shell_hover", idx)),
                shadow_scale,
                |ui| {
                    ui.set_min_width(ui.available_width());
                    header_rect = render::code_header_frame(theme)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("YAML Front Matter")
                                        .size(theme.body * 0.95)
                                        .strong()
                                        .color(theme.accent),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button(
                                                egui::RichText::new("折叠").size(theme.body * 0.85),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::Default)
                                            .clicked()
                                        {
                                            header_clicked = true;
                                            actions.push(Action::FoldToggle(idx));
                                            new_active = Some(if idx + 1 < block_count {
                                                idx + 1
                                            } else {
                                                idx.saturating_sub(1)
                                            });
                                        }
                                        if ui
                                            .button(
                                                egui::RichText::new("删除").size(theme.body * 0.85),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::Default)
                                            .clicked()
                                        {
                                            header_clicked = true;
                                            actions.push(Action::AskDeleteBlock(idx));
                                        }
                                        if ui
                                            .button(
                                                egui::RichText::new("复制").size(theme.body * 0.85),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::Default)
                                            .clicked()
                                        {
                                            copied = true;
                                            header_clicked = true;
                                        }
                                    },
                                );
                            });
                        })
                        .response
                        .rect;
                    ui.add_space(6.0);
                    render::code_divider(ui, theme);
                    ui.add_space(6.0);
                    // 部分源码模式：点进编辑区就把 `---` 围栏露出来。
                    // 缓冲里只有 yaml 正文（围栏由 `EditKind::rebuild`
                    // 写回时补），这两行是**只读标记**，与行内 `**` /
                    // `==` 光标落入时露出同一个口径。
                    render::front_matter_fence(ui, theme);
                    let out = show_caretless_text_edit(ui, te);
                    // 闭合围栏紧贴正文最后一行：它画在编辑框多留的那一行
                    // 空档上（`desired_rows` 比正文多一行，是为与渲染态
                    // 等高），因此不占布局、也不会把块再撑高一行。
                    render::front_matter_fence_below(ui, &out, theme);
                    out
                },
            )
        });
        if copied {
            let html = crate::export::source_html(&active_buf);
            crate::clipboard::copy_rich(ctx, &active_buf, &html);
            actions.push(Action::Notify("复制成功".to_string()));
        }
        // 与代码块同款：点功能栏空白/编辑区留白都把焦点还给编辑框，
        // 点三个按钮时不抢焦点（否则按钮点了等于白点）。
        let fm_row = fr.response.clone();
        let popup_open = egui::Popup::is_any_open(ui.ctx());
        let te_rect = fr.inner.inner.response.rect;
        if let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_clicked())
            && fm_row.rect.contains(p)
            && !te_rect.contains(p)
            && !(header_rect.contains(p) && (header_clicked || popup_open))
            && render::pointer_on_ui_layer(ui, p)
        {
            let had_focus = fr.inner.inner.response.has_focus();
            fr.inner.inner.response.request_focus();
            if !had_focus && !header_rect.contains(p) {
                // 点在露出的 `---` 围栏上时按 y 落光标：光标在缓冲
                // 里没有对应位置，靠 `cursor_from_pos` 会被钳到最近
                // 一行——点顶部围栏落到正文第一行的第几列、点底部
                // 围栏落到最后一行中间。上面那行 → 文首，下面那行 → 文末。
                let g = &fr.inner.inner;
                let dy = p.y - g.galley_pos.y;
                let ci = if dy < 0.0 {
                    0
                } else if dy > g.galley.size().y {
                    active_buf.chars().count()
                } else {
                    g.galley.cursor_from_pos(p - g.galley_pos).index.0
                };
                let pos = ci.min(active_buf.chars().count());
                let mut ts = fr.inner.inner.state.clone();
                ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(pos),
                )));
                ts.store(ui.ctx(), id);
                cursor_idx = pos;
                selection = None;
            }
        }
        (fr.inner.inner, fm_row)
    } else if let EditKind::CodeGroup { items, tab, quote } = &edit_kind {
        let tab = (*tab).min(items.len().saturating_sub(1));
        let quote_level = *quote;
        let mut header_rect = egui::Rect::NOTHING;
        let mut header_bar_clicked = false;
        let mut copied = false;
        let hr = ui.horizontal(|ui| {
            if quote_level > 0 {
                ui.add_space(render::quote_indent(quote_level) + 11.0);
            }
            let fr = ui
                .vertical(|ui| {
                    render::code_panel_shell(
                        ui,
                        theme,
                        ui.make_persistent_id(("code_shell_hover", idx)),
                        shadow_scale,
                        |ui| {
                            // 与独立代码块一致：功能栏开启时不再占顶部 44px 顶栏，
                            // 四个操作按钮移到第一行右上角的悬浮盒、语言按钮落在右下角；
                            // 只有收起功能栏时才保留最小控制簇。
                            if !show_toolbar {
                                let bar = render::code_group_bar(
                                    ui, theme, idx, items, tab, active_buf, false, true, actions,
                                );
                                header_rect = bar.header_rect;
                                header_bar_clicked |= bar.header_clicked;
                                if bar.copied {
                                    copied = true;
                                }
                                if bar.fold_clicked {
                                    // 折叠的是活动块：把它让给相邻块，立即退出编辑态看到折叠效果。
                                    new_active = Some(if idx + 1 < block_count {
                                        idx + 1
                                    } else {
                                        idx.saturating_sub(1)
                                    });
                                }
                                if bar.delete_clicked {
                                    new_active = Some(idx);
                                }
                                if let Some(t) = bar.switch_tab {
                                    group_tab_switch = Some(t);
                                }
                                if let Some(l) = bar.new_lang {
                                    group_lang_change = Some(l);
                                }
                                if bar.add_tab {
                                    group_add_tab = true;
                                }
                                if bar.remove_tab {
                                    group_remove_tab = true;
                                }
                            }
                            let te = build_code_te(
                                active_buf,
                                edit_kind,
                                id,
                                rows,
                                page_w,
                                code_no_wrap,
                                code_content_w,
                                theme,
                                code_layouter,
                            );
                            let prefs = render::code_prefs(ctx);
                            let marks = prefs.marks.get(&idx).cloned().unwrap_or_default();
                            if !show_toolbar {
                                ui.add_space(5.0);
                            }
                            let mut te_out: Option<egui::text_edit::TextEditOutput> = None;
                            let left_pad = 8;
                            let card = render::code_inner_card(
                                ui,
                                theme,
                                egui::Margin {
                                    left: left_pad,
                                    right: 14,
                                    top: render::frames::CODE_CARD_PAD_Y as i8,
                                    bottom: render::frames::CODE_CARD_PAD_Y as i8,
                                },
                                |ui| {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        // 行号栏宽度恒定占位：关闭行号时也保留同样宽度，切换时正文不横移。
                                        ui.add_space(render::CODE_GUTTER_W);
                                        ui.vertical(|ui| {
                                            let out = if state.code_wrap {
                                                show_caretless_text_edit(ui, te)
                                            } else {
                                                ui.scope(|ui| {
                                                    render::apply_code_scroll_style(ui, theme);
                                                    let sc = egui::ScrollArea::horizontal()
                                                        .id_salt((
                                                            "code_group_scroll_edit",
                                                            tab_key,
                                                            idx,
                                                        ))
                                                        .auto_shrink([false, true])
                                                        .show(ui, |ui| {
                                                            show_caretless_text_edit(ui, te)
                                                        });
                                                    let has_hscroll = sc.content_size.x
                                                        > sc.inner_rect.width() + 0.5;
                                                    let clip =
                                                        sc.inner_rect.intersect(ui.clip_rect());
                                                    code_scroll = Some((
                                                        clip,
                                                        has_hscroll
                                                            .then_some(sc.inner_rect.bottom()),
                                                    ));
                                                    sc.inner
                                                })
                                                .inner
                                            };
                                            te_out = Some(out);
                                        });
                                    });
                                },
                            );
                            let code_card_rect = card.response.rect;
                            if let Some(out) = te_out {
                                let lines = active_buf.lines().count().max(1);
                                let gutter_body = egui::Rect::from_min_max(
                                    egui::pos2(
                                        code_card_rect.left() + 2.0,
                                        code_card_rect.top() + 8.0,
                                    ),
                                    egui::pos2(
                                        code_card_rect.left() + 2.0 + render::CODE_GUTTER_W,
                                        code_card_rect.bottom() - 8.0,
                                    ),
                                );
                                let line_h = theme.code_line_height();
                                if show_ln {
                                    let _ = render::paint_code_gutter(
                                        ui,
                                        &ui.painter().clone(),
                                        theme,
                                        idx,
                                        lines,
                                        gutter_body,
                                        line_h,
                                        &marks,
                                        actions,
                                    );
                                } else {
                                    render::paint_code_gutter_divider(
                                        &ui.painter().clone(),
                                        theme,
                                        gutter_body,
                                    );
                                }
                                out
                            } else {
                                unreachable!()
                            }
                        },
                    )
                })
                .inner;
            fr
        });
        let fr = hr.inner;
        render::paint_code_group_marker(ui, theme, fr.response.rect);
        // 代码组悬浮层：第一行右上角操作盒（悬停浮现）+ 右下角语言/分组按钮
        // （仅在代码组处于编辑态时显示）。点击/右键/切组与代码块共用同一套浮层。
        let overlay = render::code_group_overlay(
            ui,
            theme,
            idx,
            items,
            tab,
            active_buf,
            false,
            fr.response.rect,
            true,
            true,
            actions,
        );
        header_bar_clicked |= overlay.header_clicked;
        header_rect = header_rect.union(overlay.header_rect);
        if overlay.copied {
            copied = true;
        }
        if overlay.fold_clicked {
            new_active = Some(if idx + 1 < block_count {
                idx + 1
            } else {
                idx.saturating_sub(1)
            });
        }
        if overlay.delete_clicked {
            new_active = Some(idx);
        }
        if let Some(t) = overlay.switch_tab {
            group_tab_switch = Some(t);
        }
        if let Some(l) = overlay.new_lang {
            group_lang_change = Some(l);
        }
        if overlay.add_tab {
            group_add_tab = true;
        }
        if overlay.remove_tab {
            group_remove_tab = true;
        }
        let float_lang_visible = overlay.lang_visible;
        let float_lang_rect = overlay.lang_rect;
        let float_act_visible = overlay.act_visible;
        let float_act_rect = overlay.act_rect;
        if copied {
            let html = crate::export::source_html(&active_buf);
            crate::clipboard::copy_rich(ctx, &active_buf, &html);
            actions.push(render::Action::Notify("复制成功".to_string()));
        }
        // 点代码区留白聚焦编辑框；点标签/按钮不抢焦点。
        let code_row = hr.response.union(fr.response);
        let popup_open = egui::Popup::is_any_open(ui.ctx()) || render::code_popover_open(ui.ctx());
        let te_rect = fr.inner.response.response.rect;
        let header_clicked = header_bar_clicked
            || group_tab_switch.is_some()
            || group_lang_change.is_some()
            || group_add_tab
            || group_remove_tab;
        if let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_clicked())
            && code_row.rect.contains(p)
            && !te_rect.contains(p)
            // 点在悬浮操作盒 / 语言按钮上（哪怕浮层刚收起）也不能把焦点/光标塞回正文。
            && !(float_lang_visible && float_lang_rect.expand(2.0).contains(p))
            && !(float_act_visible && float_act_rect.expand(2.0).contains(p))
            && !(header_rect.contains(p) && (header_clicked || popup_open))
            // 与代码块一致：非换行时的横向滚动条不属于编辑区。
            && !code_scroll.is_some_and(|(_, bar)| bar.is_some_and(|bt| p.y >= bt))
            && render::pointer_on_ui_layer(ui, p)
        {
            let had_focus = fr.inner.response.response.has_focus();
            fr.inner.response.response.request_focus();
            if !had_focus && !header_rect.contains(p) {
                let ci = fr
                    .inner
                    .galley
                    .cursor_from_pos(p - fr.inner.galley_pos)
                    .index
                    .0;
                let pos = ci.min(active_buf.chars().count());
                let mut ts = fr.inner.state.clone();
                ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(pos),
                )));
                ts.store(ui.ctx(), id);
                cursor_idx = pos;
                selection = None;
            }
        }
        (fr.inner, code_row)
    } else {
        unreachable!()
    };

    CodeEditOut {
        out,
        row_resp,
        code_scroll,
        cursor_idx,
        selection,
        new_active,
        lang_change,
        group_tab_switch,
        group_lang_change,
        group_add_tab,
        group_remove_tab,
    }
}
