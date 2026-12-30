//! 编辑框小工具：所有文本编辑框统一隐藏 egui 原生光标，改画与字号等高的自定义光标；
//! 标题编辑态且光标落在文字首位时，把行首 `#` 作为放在光标与文字之间的前缀绘制，
//! 标题文字整体右移让位，标记不会溢出到编辑区左侧。

use super::super::*;

/// 隐藏 egui 原生光标（通过透明描边，保留选区与闪烁重绘），
/// 返回和直接 `te.show(ui)` 相同的输出。
pub(super) fn show_caretless_text_edit(
    ui: &mut egui::Ui,
    te: egui::TextEdit<'_>,
) -> egui::widgets::text_edit::TextEditOutput {
    ui.scope(|ui| {
        ui.visuals_mut().text_cursor.stroke.color = egui::Color32::TRANSPARENT;
        te.show(ui)
    })
    .inner
}

/// 当前行高亮带 / 光标在垂直方向相对整行行框的内缩量（上下各一半）。
///
/// 段落行距是 1.5 倍时，整行行框会在文字的上下各多出约半个行距的留白。
/// 高亮带若把这段留白也铺满，空行（尤其是段尾刚「换行」还没输入文字时）
/// 的上缘会紧贴上一行的墨迹，看起来下一行贴到了上一行上；一旦落字，文字
/// 自带的上留白又让它显得正常。把高亮带与光标统一按文字实际行框向内收，
/// 留白还给行间，空行和已输入文字的行保持同一套几何，落字时不会跳动。
pub(super) fn line_content_inset(ui: &egui::Ui, row_h: f32, font_size: f32) -> f32 {
    if row_h <= 1.0 || font_size <= 0.0 {
        return 0.0;
    }
    let glyph_h = ui.fonts_mut(|f| {
        f.row_height(&egui::FontId::new(
            font_size,
            egui::FontFamily::Proportional,
        ))
    });
    ((row_h - glyph_h) * 0.5).clamp(0.0, row_h * 0.22)
}

/// 绘制智能体自动补全的半透明幽灵文字。不修改源码与布局，只在当前光标处
/// 叠加显示；有选区、失去焦点或补全位置已过期时自动隐藏。
pub(super) fn paint_ghost_completion(
    ui: &egui::Ui,
    theme: &Theme,
    state: &EditorState,
    out: &egui::widgets::text_edit::TextEditOutput,
    font_size: f32,
    font_family: egui::FontFamily,
    idx: usize,
    cursor_idx: usize,
    has_selection: bool,
) {
    if has_selection || state.cross_sel.is_some() {
        return;
    }
    let Some(ghost) = state.ghost_completion.as_ref() else {
        return;
    };
    if ghost.block != idx
        || ghost.cursor != cursor_idx
        || ghost.doc_rev != state.doc_rev
        || ghost.text.is_empty()
    {
        return;
    }
    if !out.response.response.has_focus() {
        return;
    }
    paint_ghost_text(
        ui,
        theme,
        out,
        &ghost.text,
        cursor_idx,
        font_size,
        font_family,
    );
}

/// 在任意 TextEdit 输出的光标位置绘制幽灵续写文本，并按编辑框版心宽度折行。
/// 调用方负责确认目标块 / 单元格 / 光标仍然有效且当前没有选区。
pub fn paint_ghost_text(
    ui: &egui::Ui,
    theme: &Theme,
    out: &egui::widgets::text_edit::TextEditOutput,
    ghost_text: &str,
    cursor_idx: usize,
    font_size: f32,
    font_family: egui::FontFamily,
) {
    paint_ghost_text_impl(
        ui,
        theme,
        out,
        ghost_text,
        cursor_idx,
        font_size,
        font_family,
        None,
    );
}

/// 与 `paint_ghost_text` 相同，但额外把绘制裁剪在 `clip_rect` 内（表格单元格等
/// 不能让幽灵文字溢到相邻格子里的场景）。
pub fn paint_ghost_text_clipped(
    ui: &egui::Ui,
    theme: &Theme,
    out: &egui::widgets::text_edit::TextEditOutput,
    ghost_text: &str,
    cursor_idx: usize,
    font_size: f32,
    font_family: egui::FontFamily,
    clip_rect: egui::Rect,
) {
    paint_ghost_text_impl(
        ui,
        theme,
        out,
        ghost_text,
        cursor_idx,
        font_size,
        font_family,
        Some(clip_rect),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_ghost_text_impl(
    ui: &egui::Ui,
    theme: &Theme,
    out: &egui::widgets::text_edit::TextEditOutput,
    ghost_text: &str,
    cursor_idx: usize,
    font_size: f32,
    font_family: egui::FontFamily,
    clip_to: Option<egui::Rect>,
) {
    let len = out.galley.text().chars().count();
    let cursor_c = cursor_idx.min(len);
    let c = egui::text::CCursor::new(cursor_c);
    let local = out.galley.pos_from_cursor(c);
    let origin = out.galley_pos - egui::vec2(out.galley.rect.left(), 0.0);
    let x = origin.x + local.center().x;
    let y = out.galley_pos.y + local.top();
    let font = egui::FontId::new(font_size, font_family);
    let color = theme.dim.gamma_multiply(0.85);

    // 找到光标所在视觉行：行高用于幽灵文字折行后的行距，行首字符用于取
    // 续行起始的正文左缘（列表 / 引用 / 段落的缩进列各不相同，不能写死 x）。
    let mut row_h = font_size * 1.4;
    let mut row_start = 0usize;
    let mut last_row_start = 0usize;
    let mut acc = 0usize;
    let mut found = false;
    for row in &out.galley.rows {
        row_h = row.row.size.y.max(8.0);
        let n = row.char_count_including_newline().0;
        if cursor_c < acc + n {
            row_start = acc;
            found = true;
            break;
        }
        last_row_start = acc;
        acc += n;
    }
    if !found {
        row_start = last_row_start;
    }
    let row_left_local = out
        .galley
        .pos_from_cursor(egui::text::CCursor::new(row_start));
    let row_left = origin.x + row_left_local.center().x;
    let align = out.galley.job.halign;
    // 左对齐（段落 / 列表 / 引用）的正文从当前行正文列开始；居中 / 右对齐的
    // 标题续行按整个版心对齐。完整宽度用编辑框右缘反推，保证不超过版心。
    let (line_left, full_w) = if align == egui::Align::LEFT {
        let left = row_left.min(out.response.rect.right());
        (left, (out.response.rect.right() - left).max(font_size))
    } else {
        (
            out.response.rect.left(),
            out.response.rect.width().max(font_size),
        )
    };
    let content_right = line_left + full_w;
    let avail_w = (content_right - x).max(0.0);
    let ghost_layout = |text: &str, max_w: f32, halign: egui::Align| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = max_w.max(1.0);
        job.halign = halign;
        job.append(
            text,
            0.0,
            egui::text::TextFormat {
                font_id: font.clone(),
                color,
                line_height: Some(row_h),
                ..Default::default()
            },
        );
        ui.fonts_mut(|f| f.layout_job(job))
    };
    // 续行按原段落对齐方式落在版心内：Left 原点是左缘，Center 原点是版心
    // 中点，Right 原点是右缘（与 epaint 行内对齐的坐标口径一致）。
    let tail_x = match align {
        egui::Align::Center => line_left + full_w * 0.5,
        egui::Align::Max => content_right,
        _ => line_left,
    };
    let first_char = ghost_text.chars().next();
    let first_char_w = first_char
        .filter(|ch| *ch != '\n')
        .map(|ch| {
            ghost_layout(&ch.to_string(), f32::INFINITY, egui::Align::LEFT)
                .size()
                .x
        })
        .unwrap_or(0.0);
    // 当前行剩余空间连第一个字都放不下时，整段幽灵文字直接换到下一行；
    // 否则第一行只铺当前行剩余 width，余下内容按版心完整宽度折行。
    let start_on_next_line = avail_w <= 0.0 || (first_char_w > 0.0 && avail_w < first_char_w);
    let mut clip = ui.clip_rect();
    clip.max.x = clip.max.x.min(content_right + 1.0);
    if let Some(limit) = clip_to {
        clip = clip.intersect(limit);
    }
    let painter = ui.painter().with_clip_rect(clip);
    if start_on_next_line {
        let galley = ghost_layout(&ghost_text, full_w, align);
        painter.galley(egui::pos2(tail_x, y + row_h), galley, color);
    } else {
        // 先用剩余宽度试排一次，取第一行实际能放下的字符，再把尾巴按完整
        // 版心宽度重排；否则尾巴也会被挤在窄列里，越排越窄、跑到编辑区外。
        let probe = ghost_layout(&ghost_text, avail_w, egui::Align::LEFT);
        let first_n = probe
            .rows
            .first()
            .map(|row| row.char_count_including_newline().0)
            .unwrap_or(0);
        if first_n == 0 || first_n >= ghost_text.chars().count() {
            let galley = ghost_layout(&ghost_text, avail_w, egui::Align::LEFT);
            painter.galley(egui::pos2(x, y), galley, color);
        } else {
            let split_at = ghost_text
                .char_indices()
                .nth(first_n)
                .map(|(byte, _)| byte)
                .unwrap_or(ghost_text.len());
            let (head, tail) = ghost_text.split_at(split_at);
            let head_galley = ghost_layout(head, avail_w, egui::Align::LEFT);
            painter.galley(egui::pos2(x, y), head_galley, color);
            if !tail.is_empty() {
                let tail_galley = ghost_layout(tail, full_w, align);
                painter.galley(egui::pos2(tail_x, y + row_h), tail_galley, color);
            }
        }
    }
}

/// 在编辑框之后画自定义光标：高度与当前行高亮带一致（整行行框去掉上下行距
/// 留白后的内容行高，跟随字号、行距、标题/代码/列表等块样式动态变化），
/// 并与当前行高亮带上下对齐。
pub(super) fn paint_custom_caret(
    ui: &egui::Ui,
    theme: &Theme,
    state: &mut EditorState,
    out: &egui::widgets::text_edit::TextEditOutput,
    font_size: f32,
    idx: usize,
    forced_center_y: Option<f32>,
    blank_row: bool,
    heading_prefix_left: Option<f32>,
) {
    let resp = &out.response.response;
    if !resp.has_focus() {
        return;
    }
    let Some(range) = out.cursor_range else {
        return;
    };
    // 有选区时交给原生选区高亮，不画插入光标。
    if range.primary.index != range.secondary.index {
        return;
    }
    let cursor = range.primary;
    let now = ui.input(|i| i.time);
    let key = (idx, cursor.index.0);
    let activity = resp.changed()
        || ui.input(|i| {
            i.pointer.any_pressed()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }
                    )
                })
        });
    if activity || state.caret_blink_key != Some(key) || state.caret_blink_anchor <= 0.0 {
        state.caret_blink_anchor = now;
        state.caret_blink_key = Some(key);
    }
    let visual = &ui.visuals().text_cursor;
    if visual.blink {
        let on = visual.on_duration.max(0.01) as f64;
        let off = visual.off_duration.max(0.0) as f64;
        let cycle = (on + off).max(0.02);
        let phase = (now - state.caret_blink_anchor).max(0.0) % cycle;
        if phase >= on {
            let wake = (cycle - phase).max(0.01);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(wake));
            return;
        }
        let wake = (on - phase).max(0.01);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(wake));
    }
    let local = out.galley.pos_from_cursor(cursor);
    // 与 egui 内部绘制文字时的原点一致：减去 galley 自身包围盒的左边距。
    let origin = out.galley_pos - egui::vec2(out.galley.rect.left(), 0.0);
    // 标题在文字首位露出 `#` 时，插入光标固定在预留前缀的最左端
    // （空标题没有 glyphs，pos_from_cursor 不含前导空间，统一用 helper 口径），
    // 视觉上就是「光标 → # → 标题文字」，而不是光标跑到井号后面。
    let x = match heading_prefix_left.filter(|_| cursor.index.0 == 0) {
        Some(x) => x,
        None => origin.x + local.center().x,
    };
    // 取光标所在视觉行的真实行框（与当前行高亮带同一口径：galley 行顶 + 行高），
    // 这样光标上下边缘与行高亮带严格齐平，字号 / 行距 / 标题 / 代码样式变化时
    // 自动跟随，不再用固定的「字号 × 某倍数」猜高度。
    let mut row_band: Option<(f32, f32)> = None;
    let mut acc = 0usize;
    for row in &out.galley.rows {
        let n = row.char_count_including_newline().0;
        if cursor.index.0 < acc + n {
            row_band = Some((out.galley_pos.y + row.pos.y, row.row.size.y));
            break;
        }
        acc += n;
    }
    if row_band.is_none() {
        if let Some(row) = out.galley.rows.last() {
            row_band = Some((out.galley_pos.y + row.pos.y, row.row.size.y));
        }
    }
    let blank_h = theme.blank_edit_height();
    let (center, full_h) = if blank_row {
        // 空行块本身是紧凑占位排版；光标按普通正文一整行高度画，
        // 行尾空行以落字后的段落行中心定位，中间空行沿用当前行中心。
        let cy = forced_center_y.unwrap_or_else(|| {
            row_band
                .filter(|(_, rh)| *rh > 0.5)
                .map(|(t, rh)| t + rh * 0.5)
                .unwrap_or(out.response.rect.center().y)
        });
        (cy, blank_h)
    } else if let Some((t, rh)) = row_band.filter(|(_, rh)| *rh > 0.5) {
        (t + rh * 0.5, rh)
    } else if let Some(cy) = forced_center_y {
        (cy, blank_h)
    } else {
        (
            out.response.rect.center().y,
            (font_size * theme.paragraph.lh).max(8.0),
        )
    };
    let inset = line_content_inset(ui, full_h, font_size);
    let h = (full_h - inset * 2.0).max(1.0);
    let top = center - h * 0.5;
    let rect = egui::Rect::from_min_max(egui::pos2(x - 1.0, top), egui::pos2(x + 1.0, top + h));
    // 记下光标屏幕矩形，供超链接等轻弹窗锚定在光标上方。
    state.caret_anchor = Some(rect);
    // 光标用偏紫的主题色（与引用竖线的靛蓝区分开），浅色/深色各取一档。
    let color = if theme.kind == crate::theme::ThemeKind::Dark {
        egui::Color32::from_rgb(0xa7, 0x8b, 0xfa)
    } else {
        egui::Color32::from_rgb(0x7c, 0x5c, 0xff)
    };
    // 不能用 `out.text_clip_rect` 裁剪自定义光标：空行/行首的 TextEdit 内框
    // 宽度可能恰好为 0 或只有一行高，会把光标裁成看不见/半截（表现为
    // 「光标停在空行标记点时不显示/不闪烁」）。这里只服从编辑区视口裁剪。
    ui.painter()
        .with_clip_rect(ui.clip_rect())
        .rect_filled(rect, 1.0, color);
}

/// 标题行首 `#` 前缀的总宽度（井号宽度 + 与正文的间距）。
/// 排版时作为首行 `leading_space`，让井号占据光标和标题文字之间的位置，
/// 同时标题文字整体右移，绝不向左溢出到行号 / 侧栏区。
pub(super) const HEADING_MARKER_GAP: f32 = 6.0;

/// 标题首位 `#` 前缀左缘的 x 坐标：非空标题从实际文字起点回推预留宽度；
/// 空标题没有字形（epaint 的空行尺寸不含 `leading_space`），按对齐方式
/// 用编辑框宽度直接定位，保证前缀仍在版心内且不越界。
pub(super) fn heading_prefix_left(
    out: &egui::widgets::text_edit::TextEditOutput,
    style: &crate::theme::HeadingStyle,
    prefix_w: f32,
    clip: egui::Rect,
) -> f32 {
    let has_glyph = out.galley.rows.iter().any(|row| !row.glyphs.is_empty());
    let text_x = if has_glyph {
        let origin = out.galley_pos - egui::vec2(out.galley.rect.left(), 0.0);
        origin.x
            + out
                .galley
                .pos_from_cursor(egui::text::CCursor::new(0))
                .center()
                .x
    } else {
        let r = out.response.rect;
        match style.align {
            crate::theme::HeadingAlign::Left => r.left() + prefix_w,
            crate::theme::HeadingAlign::Center => r.center().x + prefix_w * 0.5,
            crate::theme::HeadingAlign::Right => r.right(),
        }
    };
    (text_x - prefix_w).max(clip.left() + 1.0)
}

pub(super) fn heading_marker_prefix_width(
    ui: &egui::Ui,
    level: u8,
    style: &crate::theme::HeadingStyle,
    theme: &Theme,
) -> f32 {
    let marker = "#".repeat(level.clamp(1, 6) as usize);
    let font = egui::FontId::new(style.size, style.font_family());
    let w = ui
        .painter()
        .layout_no_wrap(marker, font, theme.dim)
        .size()
        .x;
    w + HEADING_MARKER_GAP
}

/// 标题编辑态的行首 `#` 标记。
///
/// 只在光标落在标题文字首位（字符下标 0）、没有选区时由调用方绘制。
/// 标记占据排版预留的前导空间：`prefix_w` 从标题文字起点向左量，
/// 绘制在光标之后、标题文字之前；标题文字已在布局里右移让位，
/// 因此不会像旧实现那样画到左侧页边距 / 行号区里。
pub(super) fn paint_heading_marker(
    ui: &egui::Ui,
    theme: &Theme,
    out: &egui::widgets::text_edit::TextEditOutput,
    level: u8,
    style: &crate::theme::HeadingStyle,
    prefix_left: f32,
) {
    let level = level.clamp(1, 6) as usize;
    let marker = "#".repeat(level);
    let color = theme.dim;
    // 与编辑框排版用同一条字体族 / 字号 / 行距口径，井号和标题处于同一基线带。
    let font = egui::FontId::new(style.size, style.font_family());
    let (row_top, row_h) = out
        .galley
        .rows
        .first()
        .map(|row| (out.galley_pos.y + row.pos.y, row.row.size.y))
        .filter(|(_, h)| *h > 0.5)
        .unwrap_or_else(|| {
            // 空标题的 galley 没有真实行高：按标题字号 × 行距兜底，并居中到编辑框。
            let h = (style.size * style.lh).max(8.0);
            (out.response.rect.center().y - h * 0.5, h)
        });
    let galley = ui.painter().layout_no_wrap(marker, font, color);
    let clip = ui.clip_rect();
    // `prefix_left` 已按文字起点 / 空标题对齐口径算好，并在视口左缘兜底，
    // 保证标记始终落在版心内，不会溢出到行号 / 侧栏区。
    let x = prefix_left;
    let y = row_top + (row_h - galley.size().y) * 0.5;
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), galley.size());
    ui.painter()
        .with_clip_rect(clip)
        .galley(rect.min, galley, color);
}
