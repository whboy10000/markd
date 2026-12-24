//! 编辑框小工具：标题块在编辑态额外露出行首 `#` 标记；
//! 所有文本编辑框统一隐藏 egui 原生光标，改画与字号等高的自定义光标。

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

/// 画出编辑框；标题块在源码标记显示态下额外补上行首 `#`。
///
/// 标题的可编辑缓冲刻意不含 `#`（行内格式的偏移、复制粘贴都按纯文字算），
/// 所以这里把标记画成编辑框左侧的独立标签：光标和选区坐标仍按纯文字计算，
/// 渲染上则与「部分源码模式」一致地露出标题级别。
pub(super) fn show_edit_text(
    ui: &mut egui::Ui,
    te: egui::TextEdit<'_>,
    heading_marker: Option<&(String, egui::FontId)>,
    id: egui::Id,
    theme: &Theme,
) -> egui::widgets::text_edit::TextEditOutput {
    let Some((marker, font)) = heading_marker else {
        return show_caretless_text_edit(ui, te);
    };
    ui.horizontal_top(|ui| {
        // 标记与正文之间留一个紧凑的空格，接近 `# 标题` 的源码间距。
        ui.spacing_mut().item_spacing.x = 4.0;
        let resp = ui.add(
            egui::Label::new(
                egui::RichText::new(marker)
                    .font(font.clone())
                    .color(theme.dim),
            )
            .selectable(false)
            .sense(egui::Sense::click()),
        );
        // 标记本身不可编辑，但点它应该像点正文行首一样把光标放到标题开头。
        if resp.clicked() {
            let mut ts = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(0),
            )));
            ts.store(ui.ctx(), id);
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        show_caretless_text_edit(ui, te.desired_width(ui.available_width().max(80.0)))
    })
    .inner
}
