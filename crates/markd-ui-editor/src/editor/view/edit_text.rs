//! 编辑框小工具：所有文本编辑框统一隐藏 egui 原生光标，改画与字号等高的自定义光标；
//! 标题在编辑态把行首 `#` 作为左侧留白浮层绘制，只在光标落到标题文字首位时露出。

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

/// 在编辑框之后画自定义光标：高度与当前视觉行的实际行高完全一致（跟随字号、
/// 行距、标题/代码/列表等块样式动态变化），并与当前行高亮带上下对齐。
pub(super) fn paint_custom_caret(
    ui: &egui::Ui,
    theme: &Theme,
    state: &mut EditorState,
    out: &egui::widgets::text_edit::TextEditOutput,
    font_size: f32,
    idx: usize,
    forced_center_y: Option<f32>,
    blank_row: bool,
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
    let x = origin.x + local.center().x;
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
    let (top, h) = if blank_row {
        // 空行块本身是紧凑占位排版；光标按普通正文一整行高度画，
        // 行尾空行以落字后的段落行中心定位，中间空行沿用当前行中心。
        let cy = forced_center_y.unwrap_or_else(|| {
            row_band
                .filter(|(_, rh)| *rh > 0.5)
                .map(|(t, rh)| t + rh * 0.5)
                .unwrap_or(out.response.rect.center().y)
        });
        (cy - blank_h * 0.5, blank_h)
    } else if let Some((t, rh)) = row_band.filter(|(_, rh)| *rh > 0.5) {
        (t, rh)
    } else if let Some(cy) = forced_center_y {
        (cy - blank_h * 0.5, blank_h)
    } else {
        let fb_h = (font_size * theme.paragraph.lh).max(8.0);
        let cy = out.response.rect.center().y;
        (cy - fb_h * 0.5, fb_h)
    };
    let rect = egui::Rect::from_min_max(egui::pos2(x - 1.0, top), egui::pos2(x + 1.0, top + h));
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

/// 标题编辑态的行首 `#` 浮层。
///
/// 井号不参与布局：画在标题文字左侧的页边距里，所以点击标题正文、移动光标、
/// 甚至光标回到首位露出井号时，标题文字都不会横向跳动。调用方只在
/// 「光标在标题文字首位（字符下标 0）且没有选区」时调用。
pub(super) fn paint_heading_marker(
    ui: &egui::Ui,
    theme: &Theme,
    out: &egui::widgets::text_edit::TextEditOutput,
    level: u8,
    style: &crate::theme::HeadingStyle,
    gutter_w: f32,
    pad: f32,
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
    // 与 `paint_custom_caret` 相同口径还原文字原点，兼容左对齐 / 居中 / 右对齐标题。
    let origin = out.galley_pos - egui::vec2(out.galley.rect.left(), 0.0);
    let text_x = origin.x
        + out
            .galley
            .pos_from_cursor(egui::text::CCursor::new(0))
            .center()
            .x;
    let clip = ui.clip_rect();
    let gap = 6.0;
    let right = text_x - gap;
    let min_left = clip.left() + 2.0;
    let available = right - min_left;
    // 页边距被调成极窄时宁可暂不显示标记，也不能压住标题第一个字。
    if available < 6.0 {
        return;
    }
    let mut font = font;
    let mut galley = ui.painter().layout_no_wrap(marker.clone(), font.clone(), color);
    if galley.size().x > available {
        let scale = (available / galley.size().x).max(0.2);
        font.size = (font.size * scale).max(6.0);
        galley = ui.painter().layout_no_wrap(marker, font, color);
    }
    if galley.size().x > available {
        return;
    }
    let x = right - galley.size().x;
    let y = row_top + (row_h - galley.size().y) * 0.5;
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), galley.size());
    // 行号栏开启且左边距很窄时，井号会伸进行号区域：先用编辑区底色垫一小块，
    // 让浮层像独立标签一样盖住当前行行号，避免数字与井号叠在一起。
    if gutter_w > 0.5 {
        let gutter_pad = super::gutter_pad(ui.ctx());
        let number_right = origin.x - pad - gutter_pad;
        if rect.left() < number_right {
            ui.painter().with_clip_rect(clip).rect_filled(
                rect.expand2(egui::vec2(4.0, 1.0)),
                4.0,
                theme.bg,
            );
        }
    }
    ui.painter()
        .with_clip_rect(clip)
        .galley(rect.min, galley, color);
}
