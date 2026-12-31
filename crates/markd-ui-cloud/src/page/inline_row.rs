//! 列表顶部原地「新建文件夹 / 新建文件」行。

use super::scope::*;
use super::style::*;
use super::*;

// 列表内「新建文件夹」行
// ---------------------------------------------------------------------------

/// 列表顶部原地出现的「新建文件 / 新建文件夹」行：图标 + 自动聚焦/全选的名称输入框 +
/// 时间列 + 状态列。回车提交，Esc 取消（不放创建 / 取消按钮）。
pub(super) trait InlineRowCols {
    fn inline_name_x(&self) -> f32;
    fn inline_name_end_x(&self) -> f32;
    fn inline_size_x(&self) -> f32;
    fn inline_time_x(&self) -> f32;
    fn inline_status_x(&self) -> f32;
    fn inline_show_size(&self) -> bool;
    fn inline_show_status(&self) -> bool;
}

impl InlineRowCols for DCols {
    fn inline_name_x(&self) -> f32 {
        self.name_x
    }
    fn inline_name_end_x(&self) -> f32 {
        self.name_x + 35.0 + self.name_max_w
    }
    fn inline_size_x(&self) -> f32 {
        self.size_x
    }
    fn inline_time_x(&self) -> f32 {
        self.time_x
    }
    fn inline_status_x(&self) -> f32 {
        self.status_x
    }
    fn inline_show_size(&self) -> bool {
        self.show_size
    }
    fn inline_show_status(&self) -> bool {
        self.show_status
    }
}

pub(super) fn new_entry_inline_row<C: InlineRowCols>(
    ui: &mut Ui,
    theme: &Theme,
    _icons: &mut IconCache,
    state: &mut CloudUiState,
    is_dir: bool,
    name: String,
    row_w: f32,
    cols: &C,
) {
    let (rect, row_resp) = ui.allocate_exact_size(vec2(row_w, ROW_H), Sense::hover());
    let pal = DrivePal::new(theme);
    let _ = row_resp;
    // 整行浅蓝底（设计稿 .inline-new） + 底部分隔线
    ui.painter().rect_filled(rect, 0.0, pal.primary_soft);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, alpha(pal.primary, if pal.dark() { 80 } else { 46 })),
    );

    // 图标：文件夹 / Markdown 文件（26×26，与普通行一致）
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + cols.inline_name_x() + 13.0, rect.center().y),
        vec2(26.0, 26.0),
    );
    paint_drive_file_icon(
        ui.painter(),
        icon_rect,
        &pal,
        is_dir,
        if is_dir { "" } else { "新建.md" },
    );

    // 名称输入框：比普通行略高 27px，蓝色聚焦描边 + 柔蓝光环
    let box_l = rect.left() + cols.inline_name_x() + 35.0;
    let box_r = (rect.left() + cols.inline_name_end_x()).max(box_l + 120.0);
    let box_rect = Rect::from_min_max(
        pos2(box_l, rect.center().y - 13.5),
        pos2(box_r, rect.center().y + 13.5),
    );
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(6), pal.surface);
    let inner = box_rect.shrink2(vec2(7.0, 1.0));

    let mut buf = name;
    let mut submit = false;
    let mut cancel = false;
    let focused;
    {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.style_mut().visuals.weak_text_color = Some(pal.muted);
        let resp = child.add(
            egui::TextEdit::singleline(&mut buf)
                .frame(egui::Frame::NONE)
                .margin(Margin::same(0))
                // 单行输入框默认会在回车时先交出焦点，导致下面判定 `has_focus` 失败、
                // 回车创建不生效；这里关闭内建回车处理，交由本行统一提交。
                .return_key(None)
                .font(FontId::proportional(12.5))
                .text_color(pal.text)
                .min_size(vec2(inner.width(), inner.height()))
                .align(Align2::LEFT_CENTER)
                .desired_width(f32::INFINITY)
                .hint_text(
                    RichText::new(if is_dir {
                        "新建文件夹"
                    } else {
                        "新建文件.md"
                    })
                    .size(12.5)
                    .color(pal.muted),
                ),
        );
        let mut has_focus = resp.has_focus();
        let fresh = if is_dir {
            state.inline.new_folder_fresh
        } else {
            state.inline.new_file_fresh
        };
        if fresh {
            resp.request_focus();
            let id = resp.id;
            let n = buf.chars().count();
            let mut ts = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(n),
            )));
            ts.store(ui.ctx(), id);
            if is_dir {
                state.inline.new_folder_fresh = false;
            } else {
                state.inline.new_file_fresh = false;
            }
            has_focus = true;
        }
        focused = has_focus;
        if (has_focus || resp.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        if has_focus && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
    }
    let painter = ui.painter();
    if focused {
        // 聚焦光环
        painter.rect_stroke(
            box_rect.expand(2.0),
            CornerRadius::same(8),
            Stroke::new(3.0, alpha(pal.primary, if pal.dark() { 44 } else { 30 })),
            StrokeKind::Inside,
        );
    }
    painter.rect_stroke(
        box_rect,
        CornerRadius::same(6),
        Stroke::new(
            1.5,
            if focused {
                pal.primary
            } else {
                pal.border_strong
            },
        ),
        StrokeKind::Inside,
    );

    if cols.inline_show_size() {
        paint_dtext(
            &painter,
            pos2(rect.left() + cols.inline_size_x(), rect.center().y),
            Align2::LEFT_CENTER,
            "–",
            11.5,
            pal.muted,
            false,
        );
    }
    let now_text = format!("今天 {}", chrono::Local::now().format("%H:%M"));
    paint_dtext(
        &painter,
        pos2(rect.left() + cols.inline_time_x(), rect.center().y),
        Align2::LEFT_CENTER,
        &now_text,
        11.5,
        pal.muted,
        false,
    );
    if cols.inline_show_status() {
        draw_pill_badge(
            &painter,
            rect.left() + cols.inline_status_x(),
            rect.center().y,
            "新建",
            pal.primary,
            pal.primary_soft,
            false,
        );
    }

    // 操作列不再放「创建 / 取消」按钮：回车直接创建，Esc 取消。
    if cancel {
        if is_dir {
            state.inline.new_folder = None;
            state.inline.new_folder_fresh = false;
        } else {
            state.inline.new_file = None;
            state.inline.new_file_fresh = false;
        }
        return;
    }
    if submit {
        let mut trimmed = buf.trim().to_string();
        if !is_dir {
            // 新建文件统一落在 Markdown 扩展名上，便于创建后直接打开
            let lower = trimmed.to_ascii_lowercase();
            if !lower.ends_with(".md") && !lower.ends_with(".markdown") {
                trimmed.push_str(".md");
            }
        }
        let invalid = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case(".md")
            || trimmed.chars().count() > 120
            || trimmed.contains('/')
            || trimmed.contains('\\');
        if invalid {
            // 名称不合法：留在原地让用户修改（与云端校验口径一致）
            if is_dir {
                state.inline.new_folder = Some(buf);
            } else {
                state.inline.new_file = Some(buf);
            }
        } else if is_dir {
            state.create_folder(trimmed);
        } else {
            state.create_file(trimmed);
        }
        return;
    }
    if is_dir {
        state.inline.new_folder = Some(buf);
    } else {
        state.inline.new_file = Some(buf);
    }
}
