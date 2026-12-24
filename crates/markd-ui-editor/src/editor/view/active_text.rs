//! 活动块的文本/代码编辑态：构造 TextEdit 与排版 layouter、按块类型渲染编辑控件，
//! 并处理编辑态的选区高亮、按下锚点、拖选上报、光标与焦点请求。
//!
//! 这里只负责「一个正在编辑的活动块」长什么样、如何响应指针；块循环、表格编辑、
//! 跨块选区聚合与帧末按键写回各自由相邻模块负责。

use super::super::*;
use super::active_overlay;
use super::code_edit;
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
    // 代码块的行数 + 1 对齐渲染态：渲染态的 code_job 会在末尾
    // 补一个换行（多一行视觉空行），编辑态用 desired_rows 预留
    // 同样高度，点击进入/退出编辑时内容不跳。
    let rows = if matches!(edit_kind, EditKind::Code { .. } | EditKind::FrontMatter) {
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
        ui.fonts_mut(|f| f.layout_job(job))
    };
    // 代码块编辑时也走高亮排版：缓冲区是纯代码，用同一套词法着色，
    // 边打字边能看到关键字/字符串的颜色，而不是退化成一片纯文本。
    let code_lang = match &edit_kind {
        EditKind::Code { lang: l, .. } | EditKind::Diagram(l) => l.as_str(),
        EditKind::CodeGroup { items, tab } => {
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
        job.halign = style.align.egui_align();
        let fmt = egui::text::TextFormat {
            font_id: egui::FontId::new(style.size, style.font_family()),
            color: theme.heading,
            underline,
            line_height: Some(style.size * style.lh),
            ..Default::default()
        };
        job.append(buf.as_str(), 0.0, fmt);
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
    let (out, row_resp) = if code_edit::is_code_edit(&edit_kind) {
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
                // 标题编辑框与渲染态同宽：此前为了给行首 `#` 标签腾位置，
                // 编辑框宽度被压成剩余宽度，居中 / 右对齐标题进入编辑时会横跳；
                // `#` 改成浮层后直接按版心宽度排版，两态文字位置完全一致。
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
        } = &edit_kind
        {
            let indent_px = (*indent).min(12) as f32 * 8.0;
            let hr = ui.horizontal(|ui| {
                ui.add_space(indent_px);
                // 与渲染态一致：标记贴近正文、复选框与圆点放大。
                ui.spacing_mut().item_spacing.x = 5.0;
                match checked {
                    Some(c) => {
                        let style = crate::ast::marker_style(marker).unwrap_or("");
                        if style.is_empty() || style == "checkbox" {
                            ui.spacing_mut().icon_width = 19.0;
                            ui.spacing_mut().icon_width_inner = 11.0;
                            ui.spacing_mut().icon_spacing = 3.0;
                            let v = &mut ui.visuals_mut().widgets;
                            v.inactive.bg_stroke = egui::Stroke::new(1.0, theme.dim);
                            v.hovered.bg_stroke = egui::Stroke::new(1.0, theme.accent);
                            v.active.bg_stroke = egui::Stroke::new(1.0, theme.accent);
                            let mut cb_state = *c;
                            let cb = ui.checkbox(&mut cb_state, "");
                            if cb.clicked() {
                                actions.push(render::Action::ToggleTask(idx));
                            }
                        } else {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            let d = (theme.body * 0.82).clamp(13.0, 18.0);
                            let color = if *c {
                                theme.dim
                            } else {
                                theme.dim.lerp_to_gamma(theme.text, 0.55)
                            };
                            let resp = render::task_list_marker(ui, style, *c, color, d);
                            if resp.clicked() {
                                actions.push(render::Action::ToggleTask(idx));
                            }
                        }
                    }
                    None => {
                        // 与渲染态一致：层级的标记样式随缩进变化。
                        let level = render::list_level(*indent);
                        if crate::ast::is_ordered_marker(marker) {
                            let mut f = theme.fmt(theme.body);
                            f.color = theme.dim;
                            let mut job = egui::text::LayoutJob::default();
                            job.append(&render::ordered_list_marker(marker, level), 0.0, f);
                            ui.label(job);
                        } else if let Some(style) = crate::ast::marker_style(marker) {
                            let d = (theme.body * 0.78).clamp(12.0, 18.0);
                            let color = theme.dim.lerp_to_gamma(theme.text, 0.55);
                            render::draw_list_bullet_style(ui, style, level, color, d);
                        } else {
                            let d = (theme.body * 0.6).clamp(7.0, 14.0);
                            let color = theme.dim.lerp_to_gamma(theme.text, 0.55);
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
                    .desired_width((ui.available_width() - 8.0).max(80.0));
                // 行内代码的圆角底色垫在文字下层。
                let code_bg = ui.painter().add(egui::Shape::Noop);
                let out = show_caretless_text_edit(ui, te);
                let mut shapes = render::inline_code_bg_shapes(&out.galley, out.galley_pos, theme);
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
                out
            });
            (hr.inner, hr.response)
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
                    let mut shapes =
                        render::inline_code_bg_shapes(&out.galley, out.galley_pos, theme);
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
                // 标题渲染态在正文上下各留 3px（H3+ 为 2px），编辑态必须同口径，
                // 否则光标从标题切到下方段落时标题块突然变高，下面整行会被顶下去。
                let heading_pad = match &edit_kind {
                    EditKind::Heading(level) => {
                        if *level <= 2 {
                            3.0
                        } else {
                            2.0
                        }
                    }
                    _ => 0.0,
                };
                // egui 0.37 的 TextEdit 会用主题里的 `interact_size.y`（默认 20px）
                // 作为最小高度；空行在局域 ui 里统一到紧凑的 `BLANK_ROW_HEIGHT`，
                // 与渲染态空行高度一致，点空行/回车不会把下方内容顶下去。
                // 标题则用与渲染态相同的 `ui.scope` 包住上下留白，块推进量一致。
                let out = if heading_pad > 0.0 {
                    ui.scope(|ui| {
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
                let mut shapes = render::inline_code_bg_shapes(&out.galley, out.galley_pos, theme);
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
                (out, None)
            };
            let mut row = out.response.response.clone();
            if let Some(p) = preview {
                row = row.union(p);
            }
            (out, row)
        }
    };

    let finished = active_overlay::finish_active_text(active_overlay::ActiveOverlayArgs {
        ui,
        theme,
        state,
        edit_kind,
        active_buf,
        block,
        idx,
        id,
        out: &out,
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
    paint_custom_caret(
        ui,
        theme,
        state,
        &out,
        caret_font_size,
        idx,
        forced_caret_center,
        blank_active,
    );
    // 标题的 `#` 只在光标真正落在标题文字首位（字符下标 0）、没有选区且编辑框
    // 持有焦点时露出。标记画在左侧页边距里、不参与布局，所以点击正文或移动光标
    // 时文字不会跳；放在 finish_active_text 之后判断，才能用上本帧点击落下的
    // 真实光标位置（包括 pending_caret 首帧定位），避免点击标题中部时闪一下 `#`。
    if let EditKind::Heading(level) = &edit_kind
        && finished.cursor_idx == 0
        && finished.selection.is_none()
        && state.cross_sel.is_none()
        && out.response.response.has_focus()
        && let Some(style) = heading_style_opt.as_ref()
    {
        paint_heading_marker(ui, theme, &out, *level, style, gutter_w, pad);
    }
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
