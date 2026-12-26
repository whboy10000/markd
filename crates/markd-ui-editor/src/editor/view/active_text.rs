//! 活动块的文本/代码编辑态：构造 TextEdit 与排版 layouter、按块类型渲染编辑控件，
//! 并处理编辑态的选区高亮、按下锚点、拖选上报、光标与焦点请求。
//!
//! 这里只负责「一个正在编辑的活动块」长什么样、如何响应指针；块循环、表格编辑、
//! 跨块选区聚合与帧末按键写回各自由相邻模块负责。

use super::super::*;
use super::active_overlay;
use super::code_edit;
use super::heading_marker_prefix_width;
use super::heading_prefix_left;
use super::paint_custom_caret;
use super::paint_heading_marker;
use super::show_caretless_text_edit;

pub(in crate::editor) struct ActiveTextArgs<'a> {
    pub ui: &'a mut egui::Ui,
    pub ctx: &'a egui::Context,
    pub theme: &'a Theme,
    pub actions: &'a mut Vec<Action>,
    pub images: &'a mut ImageCache,
    pub base_dir: Option<&'a Path>,
    pub state: &'a mut EditorState,
    pub block: &'a Block,
    pub edit_kind: &'a EditKind,
    pub active_buf: &'a mut String,
    pub block_count: usize,
    /// 回车新建的空段落（或位于连续空行段中）按完整段落行高排版。
    pub full_blank: bool,
    pub idx: usize,
    pub tab_key: u64,
    pub page_w: f32,
    pub gutter_w: f32,
    pub pad: f32,
    pub body_w: f32,
    pub clip: egui::Rect,
    pub active_multiline: bool,
    pub drag_in_progress: bool,
    pub active_sel_slot: Option<egui::layers::ShapeIdx>,
    pub changed: bool,
    pub cursor_idx: usize,
    pub selection: Option<(usize, usize)>,
    pub new_active: Option<usize>,
    pub lang_change: Option<String>,
    pub group_tab_switch: Option<usize>,
    pub group_lang_change: Option<String>,
    pub group_add_tab: bool,
    pub group_remove_tab: bool,
    pub list_tab: Option<bool>,
    pub quote_first: bool,
    pub quote_last: bool,
}

pub(in crate::editor) struct ActiveTextOut {
    pub response: egui::Response,
    pub changed: bool,
    pub cursor_idx: usize,
    pub selection: Option<(usize, usize)>,
    pub new_active: Option<usize>,
    pub lang_change: Option<String>,
    pub group_tab_switch: Option<usize>,
    pub group_lang_change: Option<String>,
    pub group_add_tab: bool,
    pub group_remove_tab: bool,
    pub list_tab: Option<bool>,
}

pub(in crate::editor) fn show_active_text(args: ActiveTextArgs<'_>) -> ActiveTextOut {
    let ActiveTextArgs {
        ui,
        ctx,
        theme,
        actions,
        images,
        base_dir,
        state,
        block: block_ref,
        edit_kind,
        active_buf,
        block_count,
        full_blank,
        idx,
        tab_key,
        page_w,
        gutter_w,
        pad,
        body_w,
        clip,
        active_multiline,
        drag_in_progress,
        active_sel_slot,
        changed,
        mut cursor_idx,
        mut selection,
        mut new_active,
        mut lang_change,
        mut group_tab_switch,
        mut group_lang_change,
        mut group_add_tab,
        mut group_remove_tab,
        mut list_tab,
        quote_first,
        quote_last,
    } = args;
    let block = block_ref;
    let id = Id::unique(("block_edit", tab_key, idx));
    // 标题只编辑文字、代码块只编辑代码（不含围栏），像 Typora 一样直接改。
    // 普通代码块按真实行数排版，与渲染态一样不在末尾预留空行；
    // Front Matter 编辑态要额外画闭合 `---` 围栏，仍多预留一行放围栏。
    let rows = if matches!(edit_kind, EditKind::Code { .. }) {
        active_buf.lines().count().max(1)
    } else if matches!(edit_kind, EditKind::FrontMatter) {
        active_buf.lines().count().max(1) + 1
    } else if block.is_multiline() {
        2
    } else {
        1
    };
    // 整段只有图片（一张或多张连续图片）时，编辑态在上方
    // 原样露出 `![文件名](路径)` 源码、下方保留图片预览；
    // 点击别处就退出编辑，只剩图片。
    let image_blocks: Option<Vec<(String, String, Option<u32>)>> = match block {
        Block::Paragraph { content, .. } => {
            let has_image = content
                .iter()
                .any(|i| matches!(i, crate::ast::Inline::Image { .. }));
            let only_images = has_image
                && content.iter().all(|i| {
                    matches!(
                        i,
                        crate::ast::Inline::Image { .. } | crate::ast::Inline::Break
                    )
                });
            only_images.then(|| {
                content
                    .iter()
                    .filter_map(|i| match i {
                        crate::ast::Inline::Image { alt, url, width } => {
                            Some((alt.clone(), url.clone(), *width))
                        }
                        _ => None,
                    })
                    .collect()
            })
        }
        _ => None,
    };
    // 编辑态行内排版：缓冲区还是原始 Markdown，但标记被隐藏，
    // 看起来就是渲染后的富文本，而不是源码。
    // 光标位置传给排版器：紧挨光标的标记要显示出来，
    // 不然在加粗文字旁边按 Shift+8 打的星号会看不见。
    let caret = state.last_cursor;
    // 上一帧的选区：行内代码被选中时用它把代码片底色换成选区色。
    let sel = state.sel;
    // 「设置 → 段落」只作用于普通段落；标题 / 列表 / 引用
    // 仍沿用各自样式，所以这里只对 Block::Paragraph 套段落口径。
    let paragraph_style_opt = match block {
        Block::Paragraph { .. } => Some(theme.paragraph.clone()),
        _ => None,
    };
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let base_size = paragraph_style_opt
            .as_ref()
            .map(|s| s.size)
            .unwrap_or(theme.body);
        let mut job = render::inline_job(
            buf.as_str(),
            theme,
            base_size,
            theme.text,
            wrap,
            if drag_in_progress { None } else { Some(caret) },
            sel,
        );
        if let Some(style) = paragraph_style_opt.as_ref() {
            render::apply_paragraph_layout(&mut job, style, theme.text);
        }
        render::strip_link_underlines(&mut job, theme.link);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    // 代码块编辑时也走高亮排版：缓冲区是纯代码，用同一套词法着色，
    // 边打字边能看到关键字/字符串的颜色，而不是退化成一片纯文本。
    let code_lang = match &edit_kind {
        EditKind::Code { lang: l, .. } | EditKind::Diagram(l) => l.as_str(),
        EditKind::CodeGroup { items, tab, .. } => {
            items.get(*tab).map(|i| i.lang.as_str()).unwrap_or_default()
        }
        // Front Matter 正文恒按 yaml 高亮，与渲染态一致。
        EditKind::FrontMatter => "yaml",
        _ => "",
    };
    // 非换行只对普通代码块 / 代码组生效；YAML Front Matter 固定折行。
    let code_always_wrap = matches!(edit_kind, EditKind::FrontMatter);
    let code_no_wrap = !state.code_wrap && !code_always_wrap;
    let mut code_layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = render::code_job_edit(buf.as_str(), code_lang, theme);
        if code_no_wrap {
            // `code_job_edit` 固定 `break_anywhere = true`，
            // 非换行时连任意字符断行也要关掉，整行交给横向滚动。
            job.wrap.max_width = f32::INFINITY;
            job.wrap.break_anywhere = false;
        } else {
            job.wrap.max_width = wrap;
            job.wrap.break_anywhere = true;
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    // 非换行编辑时 TextEdit 默认把内容宽度锁在 `desired_width`，长行会被
    // 裁在面板内、横向 ScrollArea 也拿不到溢出宽度；先量出最长行的排版宽度，
    // 再把 TextEdit 的 `desired_width` 撑到它（同源码模式口径）。
    let code_content_w = if code_no_wrap
        && matches!(
            edit_kind,
            EditKind::Code { .. } | EditKind::CodeGroup { .. }
        ) {
        code_layouter(ui, active_buf, 0.0).size().x
    } else {
        0.0
    };
    // 图表（architecture）的部分源码模式：本地图片是几千行的
    // data:image/svg+xml;base64 单行，按视口宽度软换行会铺满屏幕。
    // 折叠版把它压成一行摘要；text 与缓冲区逐字节一致，光标不错位。
    let mut diagram_layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = render::code_job_edit_folded(buf.as_str(), code_lang, theme);
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let heading_style_opt = match &edit_kind {
        EditKind::Heading(level) => Some(theme.heading_style(*level).clone()),
        _ => None,
    };
    // 标题首位露出 `#` 时，必须在本帧排版前就决定是否预留行首前导空间：
    // 用上一帧光标 + 待落光标（点击进入时）预判，真正是否露标记仍由本帧
    // `finished.cursor_idx` 决定。预判与结果不一致（比如本帧才点/移动到首位）
    // 时先按普通布局画，下一帧带前缀重排后再露出，避免在旧位置闪一下。
    let (heading_prefix_w, heading_prefix_on) = match &edit_kind {
        EditKind::Heading(level) => heading_style_opt
            .as_ref()
            .map(|style| {
                let w = heading_marker_prefix_width(ui, *level, style, theme);
                let pending_at_start = state.pending_caret.map_or(true, |p| p.x <= 2.0);
                let focused = state.focus_req == Some(idx) || ctx.memory(|m| m.has_focus(id));
                let on = cursor_idx == 0
                    && selection.is_none()
                    && state.cross_sel.is_none()
                    && pending_at_start
                    && focused;
                (w, on)
            })
            .unwrap_or((0.0, false)),
        _ => (0.0, false),
    };
    let heading_prefix_lead = if heading_prefix_on {
        heading_prefix_w
    } else {
        0.0
    };
    let mut heading_layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let style = heading_style_opt.as_ref().unwrap();
        let mix = |a: egui::Color32, b: egui::Color32, t: f32| {
            let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
            egui::Color32::from_rgba_unmultiplied(
                f(a.r(), b.r()),
                f(a.g(), b.g()),
                f(a.b(), b.b()),
                f(a.a(), b.a()),
            )
        };
        let underline = if style.underline {
            egui::Stroke::new(1.0, mix(theme.accent, theme.heading, 0.58))
        } else {
            egui::Stroke::NONE
        };
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = wrap;
        // epaint 0.37 的居中/右对齐会重排字形并忽略 `leading_space`；
        // 露出 `#` 前缀时改由外层 TextEdit `.align(...)` 对「前缀 + 文字」
        // 整个 galley 做居中/右对齐，这样前导空间在三种对齐下都生效。
        job.halign = if heading_prefix_lead > 0.0 {
            egui::Align::LEFT
        } else {
            style.align.egui_align()
        };
        let fmt = egui::text::TextFormat {
            font_id: egui::FontId::new(style.size, style.font_family()),
            color: theme.heading,
            underline,
            line_height: Some(style.size * style.lh),
            ..Default::default()
        };
        // 光标在标题首位时把 `#` 前缀当作首行前导空间：文字整体右移，
        // 井号落在光标与文字之间，不占用左侧页边距 / 行号区。
        job.append(buf.as_str(), heading_prefix_lead, fmt);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let mut code_scroll: Option<(egui::Rect, Option<f32>)> = None;
    // 空行（Block::Blank）激活时仍保持渲染态的 9px 紧凑行高：内容排版高度
    // 必须与渲染态一致，否则点一下空行/文字上方空档，下面整行就被顶下去。
    // 光标不再依赖这里的字号：原生光标已隐藏，改由 paint_custom_caret 按当前
    // 视觉行的真实行高画；行尾空行打第一个字时按「未来段落行」垂直居中，光标不往下滑。
    let blank_active = matches!(block, Block::Blank { .. });
    // 空行是文档最后一块（正在续写的位置）：它落字后会变成普通段落并撑到
    // 整行高度。这里提前把光标/当前行高亮放到那一行的垂直中心，落字瞬间
    // 光标不会先往下跳一截。中间空行下面还有内容，保持紧凑居中，不能盖住下一行。
    let blank_trailing = blank_active && idx + 1 >= block_count;
    // 回车新生成、正在编辑的空段落（最新空行标记所在块）：按参考页 contenteditable
    // 回车后的行为，占一整行段落高度并前后保留段落间距，避免光标/高亮带紧贴上一段。
    // 普通分隔空行（点击进入）仍维持 9px 紧凑高度，切换块不引起布局跳动。
    // 回车新建的空段落（含连续回车产生的每一个空行、以及文档末尾新空行）都按
    // 完整段落行高排版，块与块之间保留块间距；单个 Markdown 分隔空行仍保持紧凑。
    let blank_full = blank_active && full_blank;
    let blank_font_size = if blank_active && !blank_full {
        let extra = ui.spacing().extra_text_line_spacing;
        let target = (render::BLANK_ROW_HEIGHT - extra).max(1.0);
        let probe = egui::FontId::new(theme.body, egui::FontFamily::Proportional);
        let row = ui.fonts_mut(|f| f.row_height(&probe)).max(1.0);
        theme.body * target / row
    } else {
        theme.body
    };
    // TextEdit 本帧会原地改写 active_buf；留一份按键前快照，用于在它按单个
    // 字符删掉多码点字素簇的一半时补删整簇（见 repair_grapheme_deletion）。
    let pre_edit_buf = active_buf.clone();
    let (mut out, row_resp) = if code_edit::is_code_edit(&edit_kind) {
        let res = code_edit::show_code_edit(code_edit::CodeEditArgs {
            ui,
            ctx,
            theme,
            actions,
            state,
            edit_kind,
            active_buf: &mut *active_buf,
            code_layouter: &mut code_layouter,
            code_no_wrap,
            code_content_w,
            rows,
            idx,
            tab_key,
            block_count,
            id,
            page_w,
            cursor_idx,
            selection,
            new_active,
            lang_change,
            group_tab_switch,
            group_lang_change,
            group_add_tab,
            group_remove_tab,
        });
        code_scroll = res.code_scroll;
        cursor_idx = res.cursor_idx;
        selection = res.selection;
        new_active = res.new_active;
        lang_change = res.lang_change;
        group_tab_switch = res.group_tab_switch;
        group_lang_change = res.group_lang_change;
        group_add_tab = res.group_add_tab;
        group_remove_tab = res.group_remove_tab;
        (res.out, res.row_resp)
    } else {
        let mut te = TextEdit::multiline(active_buf)
            .id(id)
            .desired_rows(rows)
            .desired_width(page_w);
        te = match &edit_kind {
            EditKind::Heading(_) => {
                let style = heading_style_opt.as_ref().unwrap();
                let align = style.align.egui_align();
                let align2 = match align {
                    egui::Align::Min => egui::Align2::LEFT_CENTER,
                    egui::Align::Center => egui::Align2::CENTER_CENTER,
                    egui::Align::Max => egui::Align2::RIGHT_CENTER,
                };
                // 标题编辑框与渲染态同宽，按版心宽度排版：只有光标落到文字
                // 首位时，layouter 才在首行追加 `#` 前缀的前导空间，正文让位；
                // 点击标题其它位置/光标不在首位时版式与渲染态完全一致。
                te.desired_width(body_w)
                    .layouter(&mut heading_layouter)
                    .text_color(theme.heading)
                    .align(align2)
                    .frame(egui::Frame::NONE)
                    .return_key(Option::<egui::KeyboardShortcut>::None)
            }
            // 代码类块（代码块 / Front Matter / 代码组）在 show_code_edit 中单独构建。
            EditKind::Code { .. } | EditKind::FrontMatter | EditKind::CodeGroup { .. } => {
                unreachable!()
            }
            EditKind::Diagram(_) => te
                .font(egui::FontId::new(theme.mono, egui::FontFamily::Monospace))
                .text_color(theme.text)
                .layouter(&mut diagram_layouter)
                .frame(
                    egui::Frame::NONE
                        .fill(theme.code_bg)
                        .inner_margin(12.0)
                        .corner_radius(6.0),
                ),
            // 段落/列表：TextEdit 主题默认的垂直 margin 会让
            // 编辑态比渲染态（Label 无 margin）高约 5px，点击进入
            // 编辑时整块往下跳。归零后两态高度一致，块不再跳动。
            EditKind::Source | EditKind::List { .. } | EditKind::Quote { .. } => {
                // `return_key(None)` 会吞掉 TextEdit 里的回车。
                // 单行块需要它：帧末靠 Enter 把光标后的文字拆成新块。
                // 多行块（公式 `$$...$$`、Div 等）本来就该在块内
                // 换行——帧末的拆块分支已用 `active_multiline` 跳过，
                // 这里再吞回车就只剩「按了没反应」。与代码块 /
                // Front Matter 的口径统一：多行块让 TextEdit 自己换行。
                let mut styled = if image_blocks.is_some() {
                    // 图片源码原样显示 `![文件名](路径)`：
                    // 隐藏标记的 inline_job 会把地址折掉，
                    // 看不到完整路径，不符合图片源码模式的预期。
                    te.font(egui::FontId::new(
                        theme.body * 0.85,
                        egui::FontFamily::Monospace,
                    ))
                    .text_color(theme.dim)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(page_w)
                } else {
                    te.font(egui::FontId::new(
                        blank_font_size,
                        egui::FontFamily::Proportional,
                    ))
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .layouter(&mut layouter)
                };
                if !active_multiline {
                    styled = styled.return_key(Option::<egui::KeyboardShortcut>::None);
                }
                styled
            }
        };
        if let EditKind::List {
            indent,
            marker,
            checked,
            quote,
        } = &edit_kind
        {
            let quote_level = *quote;
            let indent_px = render::list_indent_px(*indent);
            let quote_pad = if quote_level > 0 {
                render::quote_indent(quote_level) + theme.quote_bar_width + render::QUOTE_PAD_X
            } else {
                0.0
            };
            let right_pad = if quote_level > 0 {
                render::QUOTE_PAD_X
            } else {
                0.0
            };
            let row = |row_ui: &mut egui::Ui| -> (_, egui::Response) {
                let hr = row_ui.horizontal(|ui| {
                    ui.add_space(quote_pad + indent_px);
                    // 与渲染态一致：标记贴近正文、复选框与圆点放大。
                    ui.spacing_mut().item_spacing.x = 5.0;
                    match checked {
                        Some(c) => {
                            let style = crate::ast::marker_style(marker).unwrap_or("");
                            if style.is_empty() || style == "checkbox" {
                                let ms = theme.list_marker_scale;
                                ui.spacing_mut().icon_width = 19.0 * ms;
                                ui.spacing_mut().icon_width_inner = 11.0 * ms;
                                ui.spacing_mut().icon_spacing = 3.0 * ms;
                                let v = &mut ui.visuals_mut().widgets;
                                v.inactive.bg_stroke =
                                    egui::Stroke::new(1.0, theme.list_marker_color);
                                v.hovered.bg_stroke = egui::Stroke::new(1.0, theme.accent);
                                v.active.bg_stroke = egui::Stroke::new(1.0, theme.accent);
                                let mut cb_state = *c;
                                let cb = ui.checkbox(&mut cb_state, "");
                                if cb.clicked() {
                                    actions.push(render::Action::ToggleTask(idx));
                                }
                            } else {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let d = ((theme.body * 0.82).clamp(13.0, 18.0)
                                    * theme.list_marker_scale)
                                    .max(4.0);
                                let color = theme.list_marker_color;
                                let resp = render::task_list_marker(ui, style, *c, color, d);
                                if resp.clicked() {
                                    actions.push(render::Action::ToggleTask(idx));
                                }
                            }
                        }
                        None => {
                            // 与渲染态一致：层级的标记样式随缩进变化，大小与颜色跟随列表设置。
                            let level = render::list_level(*indent);
                            if crate::ast::is_ordered_marker(marker) {
                                let mut f = theme.fmt(theme.body * theme.list_marker_scale);
                                f.color = theme.list_marker_color;
                                let mut job = egui::text::LayoutJob::default();
                                job.append(&render::ordered_list_marker(marker, level), 0.0, f);
                                ui.label(job);
                            } else if let Some(style) = crate::ast::marker_style(marker) {
                                let d = ((theme.body * 0.78).clamp(12.0, 18.0)
                                    * theme.list_marker_scale)
                                    .max(4.0);
                                let color = theme.list_marker_color;
                                render::draw_list_bullet_style(ui, style, level, color, d);
                            } else {
                                let d = ((theme.body * 0.6).clamp(7.0, 14.0)
                                    * theme.list_marker_scale)
                                    .max(3.0);
                                let color = theme.list_marker_color;
                                render::draw_list_bullet(ui, level, color, d);
                            }
                        }
                    }
                    // Tab / Shift+Tab 在列表项里表示调整缩进层级，
                    // 不能让它变成 \t 插进正文，也不能把焦点移走。
                    let shift_tab = ui.input(|i| {
                        i.events.iter().find_map(|e| match e {
                            egui::Event::Key {
                                key: Key::Tab,
                                pressed: true,
                                modifiers,
                                ..
                            } => Some(modifiers.shift),
                            _ => None,
                        })
                    });
                    if let Some(shift_tab) = shift_tab {
                        list_tab = Some(shift_tab);
                        ui.ctx().input_mut(|i| {
                            i.events.retain(|e| {
                                !matches!(
                                    e,
                                    egui::Event::Key {
                                        key: Key::Tab,
                                        pressed: true,
                                        ..
                                    }
                                )
                            });
                        });
                    }
                    let te = te
                        .event_filter(egui::EventFilter {
                            tab: true,
                            ..Default::default()
                        })
                        .desired_width((ui.available_width() - 8.0 - right_pad).max(80.0));
                    // 行内代码的圆角底色垫在文字下层。
                    let code_bg = ui.painter().add(egui::Shape::Noop);
                    let out = show_caretless_text_edit(ui, te);
                    let styles = crate::ast::inline_code_styles_in_source(&out.galley.job.text);
                    let mut shapes = render::inline_code_bg_shapes_styled(
                        &out.galley,
                        out.galley_pos,
                        theme,
                        &styles,
                    );
                    let tag_hover = ui.input(|i| i.pointer.hover_pos());
                    shapes.extend(render::tag_bg_shapes(
                        &out.galley,
                        out.galley_pos,
                        theme,
                        tag_hover,
                    ));
                    if !shapes.is_empty() {
                        ui.painter().set(code_bg, egui::Shape::Vec(shapes));
                    }
                    paint_link_underlines(ui, &out, theme);
                    out
                });
                (hr.inner, hr.response)
            };
            if quote_level > 0 {
                let outer = ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    if quote_first {
                        ui.add_space(render::QUOTE_PAD_Y);
                    }
                    let r = row(ui);
                    if quote_last {
                        ui.add_space(render::QUOTE_PAD_Y);
                    }
                    r
                });
                (outer.inner.0, outer.response)
            } else {
                row(ui)
            }
        } else if let EditKind::Quote { level } = &edit_kind {
            // 引用编辑态与渲染态一致：左侧竖线 + 18px/13px 内边距，
            // 正文加粗、引用配色，不显示 `>` 源码标记。
            // 竖线与背景由编辑器按连续引用组统一画（见 view/mod.rs），
            // 这样编辑态/渲染态与参考网页的整块引用外观完全一致。
            let indent_px = render::quote_indent(*level);
            let pad_left = indent_px + theme.quote_bar_width + render::QUOTE_PAD_X;
            let bold_family = egui::FontFamily::Name("markd-bold".into());
            let mut quote_layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                let mut job = render::inline_job(
                    buf.as_str(),
                    theme,
                    theme.body,
                    theme.quote,
                    wrap,
                    if drag_in_progress { None } else { Some(caret) },
                    sel,
                );
                // 只把引用正文（普通文字，颜色为引用色）换成粗体；
                // 透明标记、链接、行内代码等保持原样式。
                for section in &mut job.sections {
                    if section.format.font_id.family == egui::FontFamily::Proportional
                        && section.format.color == theme.quote
                    {
                        section.format.font_id = egui::FontId::new(theme.body, bold_family.clone());
                    }
                }
                render::strip_link_underlines(&mut job, theme.link);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let outer = ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                if quote_first {
                    ui.add_space(render::QUOTE_PAD_Y);
                }
                let hr = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(pad_left);
                    let te = te
                        .text_color(theme.quote)
                        .layouter(&mut quote_layouter)
                        .desired_width((ui.available_width() - render::QUOTE_PAD_X).max(80.0));
                    // 行内代码的圆角底色垫在文字下层。
                    let code_bg = ui.painter().add(egui::Shape::Noop);
                    let out = show_caretless_text_edit(ui, te);
                    let mut shapes = {
                        let styles = crate::ast::inline_code_styles_in_source(&out.galley.job.text);
                        render::inline_code_bg_shapes_styled(
                            &out.galley,
                            out.galley_pos,
                            theme,
                            &styles,
                        )
                    };
                    let tag_hover = ui.input(|i| i.pointer.hover_pos());
                    shapes.extend(render::tag_bg_shapes(
                        &out.galley,
                        out.galley_pos,
                        theme,
                        tag_hover,
                    ));
                    if !shapes.is_empty() {
                        ui.painter().set(code_bg, egui::Shape::Vec(shapes));
                    }
                    paint_link_underlines(ui, &out, theme);
                    out
                });
                if quote_last {
                    ui.add_space(render::QUOTE_PAD_Y);
                }
                hr.inner
            });
            (outer.inner, outer.response)
        } else {
            // 图片块：上方露出 `![文件名](路径)` 源码，
            // 下方保留图片预览（可拖动右下角缩放）；
            // 点别处即退出这种模式。
            let (out, preview) = if let Some(imgs) = &image_blocks {
                let mut prev: Option<egui::Response> = None;
                let out = ui
                    .vertical(|ui| {
                        let out = show_caretless_text_edit(ui, te);
                        ui.add_space(2.0);
                        for (no, (alt, url, width)) in imgs.iter().enumerate() {
                            let (r, resized) = render::image_preview(
                                ui,
                                alt,
                                url,
                                theme,
                                ctx,
                                images,
                                base_dir,
                                *width,
                                crate::ast::Align::Center,
                                None,
                                (idx, no),
                            );
                            if let Some(w) = resized {
                                actions.push(render::Action::ResizeImage(idx, no, w));
                            }
                            if let Some(a) = render::image_context_action(&r, idx, no, url, ctx) {
                                actions.push(a);
                            }
                            prev = Some(match prev.take() {
                                Some(p) => p.union(r),
                                None => r,
                            });
                        }
                        out
                    })
                    .inner;
                (out, prev)
            } else {
                // 行内代码的圆角底色垫在文字下层。
                let code_bg = ui.painter().add(egui::Shape::Noop);
                // 标题块内上下留白与渲染态共用同一口径，避免进出编辑时标题块高度跳动。
                let heading_pad = match &edit_kind {
                    EditKind::Heading(level) => render::heading_inner_pad(*level),
                    _ => 0.0,
                };
                // egui 0.37 的 TextEdit 会用主题里的 `interact_size.y`（默认 20px）
                // 作为最小高度；空行在局域 ui 里统一到紧凑的 `BLANK_ROW_HEIGHT`，
                // 与渲染态空行高度一致，点空行/回车不会把下方内容顶下去。
                // 标题则用与渲染态相同的 `ui.scope` 包住上下留白，块推进量一致。
                let out = if heading_pad > 0.0 {
                    ui.scope(|ui| {
                        // 与渲染态标题一致：清零 item_spacing，上下留白才严格等于 heading_pad。
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add_space(heading_pad);
                        let out = show_caretless_text_edit(ui, te);
                        ui.add_space(heading_pad);
                        out
                    })
                    .inner
                } else if blank_active {
                    let blank_h = if blank_full {
                        theme.blank_edit_height()
                    } else {
                        render::BLANK_ROW_HEIGHT
                    };
                    ui.scope(|ui| {
                        ui.spacing_mut().interact_size.y = blank_h;
                        show_caretless_text_edit(ui, te)
                    })
                    .inner
                } else {
                    show_caretless_text_edit(ui, te)
                };
                let styles = crate::ast::inline_code_styles_in_source(&out.galley.job.text);
                let mut shapes = render::inline_code_bg_shapes_styled(
                    &out.galley,
                    out.galley_pos,
                    theme,
                    &styles,
                );
                let tag_hover = ui.input(|i| i.pointer.hover_pos());
                shapes.extend(render::tag_bg_shapes(
                    &out.galley,
                    out.galley_pos,
                    theme,
                    tag_hover,
                ));
                if !shapes.is_empty() {
                    ui.painter().set(code_bg, egui::Shape::Vec(shapes));
                }
                paint_link_underlines(ui, &out, theme);
                (out, None)
            };
            let mut row = out.response.response.clone();
            if let Some(p) = preview {
                row = row.union(p);
            }
            (out, row)
        }
    };

    let mut changed = changed;
    if active_overlay::repair_grapheme_deletion(
        ctx,
        id,
        &pre_edit_buf,
        active_buf,
        &mut out,
        &mut cursor_idx,
        &mut selection,
    ) {
        changed = true;
    }
    let finished = active_overlay::finish_active_text(active_overlay::ActiveOverlayArgs {
        ui,
        theme,
        state,
        edit_kind,
        active_buf,
        block,
        idx,
        id,
        out: &mut out,
        row_resp,
        code_scroll,
        actions,
        active_sel_slot,
        clip,
        gutter_w,
        pad,
        body_w,
        changed,
        cursor_idx,
        selection,
        blank_trailing,
    });
    // 所有文本编辑框统一画自定义光标：高度 = 光标所在视觉行的真实行高，
    // 与当前行高亮带上下齐平，并随字号、行距、标题/代码等样式动态变化。
    let caret_font_size = match &edit_kind {
        EditKind::Heading(_) => heading_style_opt
            .as_ref()
            .map(|s| s.size)
            .unwrap_or(theme.body),
        EditKind::Code { .. } | EditKind::FrontMatter | EditKind::CodeGroup { .. } => theme.mono,
        EditKind::Diagram(_) => theme.mono,
        EditKind::Source => {
            if image_blocks.is_some() {
                theme.body * 0.85
            } else if matches!(block, Block::Paragraph { .. } | Block::Blank { .. }) {
                theme.paragraph.size
            } else {
                theme.body
            }
        }
        _ => theme.body,
    };
    // 行尾空行：光标放在落字后那一整行的垂直中心，和普通段落光标对齐；
    // 空行本身仍占紧凑 9px，文档高度和上方内容都不受影响。
    let forced_caret_center =
        blank_trailing.then(|| out.response.rect.top() + theme.blank_edit_height() * 0.5);
    let heading_prefix_left = if heading_prefix_on {
        heading_style_opt
            .as_ref()
            .map(|style| heading_prefix_left(&out, style, heading_prefix_w, clip))
    } else {
        None
    };
    paint_custom_caret(
        ui,
        theme,
        state,
        &out,
        caret_font_size,
        idx,
        forced_caret_center,
        blank_active,
        heading_prefix_left,
    );
    // 标题的 `#` 只在光标真正落在标题文字首位（字符下标 0）、没有选区且编辑框
    // 持有焦点时露出。标记画在光标之后、标题文字之前的前导空间里；放在
    // finish_active_text 之后判断，才能用上本帧点击落下的真实光标位置
    // （包括 pending_caret 首帧定位），避免点击标题中部时闪一下 `#`。
    if let EditKind::Heading(level) = &edit_kind
        && finished.cursor_idx == 0
        && finished.selection.is_none()
        && state.cross_sel.is_none()
        && out.response.response.has_focus()
        && let Some(style) = heading_style_opt.as_ref()
    {
        if let Some(prefix_left) = heading_prefix_left {
            paint_heading_marker(ui, theme, &out, *level, style, prefix_left);
        } else {
            // 本帧才把光标落到首位：等下一帧按带前缀的布局重排后再露出井号。
            ui.ctx().request_repaint();
        }
    }
    paint_inline_code_flash(ui, &out, idx);
    ActiveTextOut {
        response: finished.response,
        changed: finished.changed,
        cursor_idx: finished.cursor_idx,
        selection: finished.selection,
        new_active,
        lang_change,
        group_tab_switch,
        group_lang_change,
        group_add_tab,
        group_remove_tab,
        list_tab,
    }
}

/// 编辑态链接也改画贴基线的下划线：TextEdit 的 galley 已在 layouter 里剥掉
/// 内置下划线（见 `render::strip_link_underlines`），这里按排版后的字符区间
/// 把下划线叠在文字上层，口径与渲染态 `text_response` 完全一致。
fn paint_link_underlines(ui: &egui::Ui, out: &egui::text_edit::TextEditOutput, theme: &Theme) {
    let ranges = render::link_underline_ranges(&out.galley.job);
    if ranges.is_empty() {
        return;
    }
    // 与 active_overlay 的自定义光标同口径：TextEdit 的 galley_pos 是控件左上，
    // 非左对齐排版时 galley 自身会带负的 rect.left，绘制原点要把它扣回来。
    let origin = out.galley_pos - egui::vec2(out.galley.rect.left(), 0.0);
    let shapes = render::underline_shapes(
        &out.galley,
        origin,
        &ranges,
        render::link_underline_color(theme),
        render::LINK_UNDERLINE_THICKNESS,
    );
    if !shapes.is_empty() {
        ui.painter()
            .with_clip_rect(ui.clip_rect())
            .add(egui::Shape::Vec(shapes));
    }
}

/// 插入行内代码芯片后的 380ms 扩散描边动画（对齐网页 `inserted.animate` 的
/// `boxShadow: 0 0 0 3px rgba(99,102,241,.26) → 0 0 0 0 transparent`）。
fn paint_inline_code_flash(ui: &egui::Ui, out: &egui::text_edit::TextEditOutput, idx: usize) {
    let key = egui::Id::unique("markd_inline_code_flash");
    let Some((block, a, z, t0)) = ui
        .ctx()
        .data(|d| d.get_temp::<(usize, usize, usize, f64)>(key))
    else {
        return;
    };
    if block != idx || z <= a {
        return;
    }
    let elapsed = ui.input(|i| i.time) - t0;
    if elapsed < 0.0 || elapsed > 0.38 {
        if elapsed > 0.38 {
            ui.ctx()
                .data_mut(|d| d.remove::<(usize, usize, usize, f64)>(key));
        }
        return;
    }
    let g = &out.galley;
    let len = g.job.text.chars().count();
    let r0 = g.pos_from_cursor(egui::text::CCursor::new(a.min(len)));
    let r1 = g.pos_from_cursor(egui::text::CCursor::new(z.min(len)));
    let local = egui::Rect::from_min_max(
        egui::pos2(r0.left(), r0.top()),
        egui::pos2(r1.left().max(r0.left() + 1.0), r1.bottom()),
    );
    let rect = local
        .translate(out.galley_pos.to_vec2())
        .expand2(egui::vec2(4.0, 2.0));
    let t = (elapsed / 0.38) as f32;
    let e = cubic_bezier_ease(t, (0.22, 1.0, 0.36, 1.0));
    let alpha = (0.26 * (1.0 - e)).clamp(0.0, 1.0);
    let color = egui::Color32::from_rgba_unmultiplied(99, 102, 241, (alpha * 255.0) as u8);
    let spread = 3.0 * (1.0 - e);
    ui.painter().rect_stroke(
        rect.expand(spread),
        7.0 + spread,
        egui::Stroke::new(2.0, color),
        egui::StrokeKind::Outside,
    );
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(8));
}
