//! 表格几何布局与绘制：列宽计算、拖拽手柄、网格线、吸顶表头、折叠页脚与外框。

use crate::ast::Align;
use crate::theme::Theme;
use crate::workspace::TableBorderStyle;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CursorIcon, FontFamily, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2,
};

use crate::config::{TablePalette, table_cell_fill, table_palette};

/// 按内容长度分配列宽（「智能列宽」）。不开启或只有一列时退回平分。
/// 结果之和恒等于 `avail`，且每列不会细到塞不下内容；渲染态与编辑态共用同一套口径，
/// 进入/退出编辑时列宽不跳。
pub fn table_column_widths(
    ui: &mut Ui,
    theme: &Theme,
    cols: usize,
    avail: f32,
    smart: bool,
    rows_plain: &[Vec<String>],
) -> Vec<f32> {
    table_column_widths_weighted(ui, theme, cols, avail, smart, rows_plain, None)
}

/// 与 [`table_column_widths`] 相同，但优先使用用户拖拽保存的列宽权重
/// （来自表格分隔行连字符数量，见 `ast::table_width_weights`）。
/// 权重长度必须与当前列数一致，否则（例如刚插入/删除了列）回退到智能列宽。
pub fn table_column_widths_weighted(
    ui: &mut Ui,
    theme: &Theme,
    cols: usize,
    avail: f32,
    smart: bool,
    rows_plain: &[Vec<String>],
    weights: Option<&[f32]>,
) -> Vec<f32> {
    let cols = cols.max(1);
    let avail = avail.max(60.0);
    if let Some(weights) = weights
        && weights.len() == cols
        && weights.iter().all(|w| w.is_finite() && *w > 0.0)
        && let Some(out) = distribute_column_weights(weights, avail)
    {
        return out;
    }
    let equal = avail / cols as f32;
    if !smart || cols <= 1 {
        return vec![equal; cols];
    }
    let font_size = crate::config::table_text_size(theme, &crate::config::table_display(ui.ctx()));
    let body_font = FontId::proportional(font_size);
    let head_font = FontId::new(font_size, FontFamily::Name("markd-bold".into()));
    let mut desired = vec![0.0f32; cols];
    for (ri, row) in rows_plain.iter().enumerate() {
        let font = if ri == 0 { &head_font } else { &body_font };
        for (ci, text) in row.iter().enumerate().take(cols) {
            let mut max_line = 0.0f32;
            for line in text.replace("<br>", "\n").split('\n') {
                if line.is_empty() {
                    continue;
                }
                let w = ui.fonts_mut(|f| {
                    f.layout_no_wrap(line.to_owned(), font.clone(), Color32::PLACEHOLDER)
                        .size()
                        .x
                });
                max_line = max_line.max(w);
            }
            desired[ci] = desired[ci].max(max_line);
        }
    }
    let min_w = 56.0f32.min(equal);
    let cap = (avail * 0.56).max(min_w);
    let wanted: Vec<f32> = desired
        .iter()
        .map(|w| (w + 30.0).max(64.0).min(cap))
        .collect();
    let sum: f32 = wanted.iter().sum();
    if sum <= 0.0 {
        return vec![equal; cols];
    }
    if sum <= avail {
        let extra = avail - sum;
        wanted.iter().map(|w| w + extra * (w / sum)).collect()
    } else {
        let room = (avail - min_w * cols as f32).max(0.0);
        let weights: Vec<f32> = wanted.iter().map(|w| (w - min_w).max(0.0)).collect();
        let wsum: f32 = weights.iter().sum();
        if wsum <= 0.0 {
            vec![equal; cols]
        } else {
            weights.iter().map(|w| min_w + room * (w / wsum)).collect()
        }
    }
}

/// 表格超过该列数时启用横向滚动（默认 5 列）。
pub const TABLE_HSCROLL_COL_THRESHOLD: usize = 5;

/// 列数超过阈值且开启「多列横向滚动」时，给表格内容分配比视口更宽的宽度，
/// 多出的列通过底部横向滚动条查看。每多一列增加约 0.18 个视口宽度，
/// 既保证 6 列起一定出现滚动条，也避免列被压得过窄。
pub fn table_scroll_content_width(viewport_w: f32, cols: usize, enabled: bool) -> f32 {
    let viewport_w = viewport_w.max(60.0);
    if enabled && cols > TABLE_HSCROLL_COL_THRESHOLD {
        viewport_w * (1.0 + 0.18 * (cols - TABLE_HSCROLL_COL_THRESHOLD) as f32)
    } else {
        viewport_w
    }
}

/// 最小列宽：用户拖拽时不会把任何一列压得完全无法阅读。
pub const TABLE_MIN_COL_WIDTH: f32 = 48.0;

/// 按权重把 `avail` 铺满各列，保证每列不低于最小列宽且总和恒等于 `avail`。
fn distribute_column_weights(weights: &[f32], avail: f32) -> Option<Vec<f32>> {
    let cols = weights.len();
    if cols == 0 {
        return None;
    }
    let sum: f32 = weights.iter().sum();
    if sum <= 0.0 || !sum.is_finite() {
        return None;
    }
    let min_w = TABLE_MIN_COL_WIDTH.min(avail / cols as f32 * 0.5);
    let mut out: Vec<f32> = weights
        .iter()
        .map(|w| (w / sum * avail).max(min_w))
        .collect();
    let total: f32 = out.iter().sum();
    if total > avail + 0.01 {
        let room: f32 = out.iter().map(|w| (w - min_w).max(0.0)).sum();
        if room > 0.0 {
            let over = total - avail;
            for w in &mut out {
                let r = (*w - min_w).max(0.0);
                *w -= over * r / room;
            }
        }
    }
    let diff = avail - out.iter().sum::<f32>();
    if let Some(last) = out.last_mut() {
        *last += diff;
    }
    Some(out)
}

/// 拖拽列宽时的一次进行中状态（写到 egui 临时数据里，挂在块下标上）。
#[derive(Clone, Debug)]
pub struct TableColDrag {
    /// 正在拖的分隔线：第 `boundary` 列与第 `boundary + 1` 列之间。
    pub boundary: usize,
    /// 按下时指针的屏幕 x（用于把指针位移换算成相邻两列的宽度变化）。
    pub press_x: f32,
    /// 开始拖拽时各列宽度（相邻两列的和保持不变）。
    pub start: Vec<f32>,
    /// 当前帧应使用的宽度。
    pub widths: Vec<f32>,
}

fn table_col_drag_id(idx: usize) -> Id {
    Id::unique(("table_col_drag", idx))
}

fn table_col_resize_busy_id(idx: usize) -> Id {
    Id::unique(("table_col_resize_busy", idx))
}

/// 本帧是否有列宽拖拽手柄处于悬停/拖拽中。编辑区的跨块拖选与块点击逻辑
/// 用它在拖列宽时让位，避免把拖分隔线误判成点表格/选整张表。
pub fn table_col_resize_busy(ctx: &egui::Context, idx: usize) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(table_col_resize_busy_id(idx))
            .unwrap_or(false)
    })
}

/// 相邻两列按指针位移重分配宽度：只改变这两列，其余列保持不动，总和不变。
pub(crate) fn resize_adjacent_columns(start: &[f32], boundary: usize, delta: f32) -> Vec<f32> {
    let mut out = start.to_vec();
    if boundary + 1 >= out.len() {
        return out;
    }
    let sum = out[boundary] + out[boundary + 1];
    let min_w = TABLE_MIN_COL_WIDTH.min(sum * 0.25);
    let left = (out[boundary] + delta).clamp(min_w, sum - min_w);
    out[boundary] = left;
    out[boundary + 1] = sum - left;
    out
}

/// 取当前帧的列宽：若正在拖拽某条分隔线，按本帧指针位置实时重算相邻两列宽度；
/// 否则使用调用方传入的基准列宽（智能列宽或已保存权重）。
pub fn table_col_drag_widths(ctx: &egui::Context, idx: usize, base: &[f32]) -> Vec<f32> {
    let Some(mut drag) = ctx.data(|d| d.get_temp::<TableColDrag>(table_col_drag_id(idx))) else {
        return base.to_vec();
    };
    if drag.start.len() != base.len() || drag.boundary + 1 >= base.len() {
        ctx.data_mut(|d| d.remove::<TableColDrag>(table_col_drag_id(idx)));
        return base.to_vec();
    }
    let pointer_x = ctx.input(|i| {
        i.pointer
            .interact_pos()
            .or_else(|| i.pointer.hover_pos())
            .map(|p| p.x)
    });
    if let Some(px) = pointer_x {
        drag.widths = resize_adjacent_columns(&drag.start, drag.boundary, px - drag.press_x);
        ctx.data_mut(|d| d.insert_temp(table_col_drag_id(idx), drag.clone()));
    }
    drag.widths
}

/// 列宽拖拽 UI 的回传结果。
#[derive(Default)]
pub struct TableResizeOutcome {
    /// 本帧指针正悬停在分隔线上，或正在拖拽（用于屏蔽单元格点击/框选）。
    pub active: bool,
    /// 拖拽松手时回传最终列宽，由调用方写回表格源码。
    pub commit: Option<Vec<f32>>,
}

/// 在表格列与列之间画可拖拽的分隔线手柄：悬停显示紫色高亮线与左右拖拽指针，
/// 按住左右拖动即可调整相邻两列宽度。渲染态与编辑态共用同一套几何/交互。
pub fn table_column_resize_ui(
    ui: &mut Ui,
    theme: &Theme,
    idx: usize,
    col_widths: &[f32],
    row_rects: &[Vec<Rect>],
) -> TableResizeOutcome {
    let mut out = TableResizeOutcome::default();
    let ctx = ui.ctx().clone();
    let id = table_col_drag_id(idx);
    ctx.data_mut(|d| d.insert_temp(table_col_resize_busy_id(idx), false));
    let Some(first_row) = row_rects.first() else {
        return out;
    };
    if col_widths.len() < 2 || first_row.len() < 2 {
        if ctx.data(|d| d.get_temp::<TableColDrag>(id).is_some())
            && !ctx.input(|i| i.pointer.primary_down())
        {
            ctx.data_mut(|d| d.remove::<TableColDrag>(id));
        }
        return out;
    }
    let raw_top = first_row
        .iter()
        .map(|r| r.top())
        .fold(f32::INFINITY, f32::min);
    let raw_bottom = row_rects
        .last()
        .and_then(|row| row.first())
        .map(|r| r.bottom())
        .unwrap_or(raw_top);
    let clip = ui.clip_rect();
    let top = raw_top.max(clip.top());
    let bottom = raw_bottom.min(clip.bottom());
    if bottom <= top + 1.0 {
        return out;
    }
    let pal = table_palette(theme);
    let existing = ctx.data(|d| d.get_temp::<TableColDrag>(id));
    let pointer_x = ctx.input(|i| {
        i.pointer
            .interact_pos()
            .or_else(|| i.pointer.hover_pos())
            .map(|p| p.x)
    });
    for ci in 0..col_widths.len().saturating_sub(1) {
        let Some(cell_rect) = first_row.get(ci) else {
            break;
        };
        let x = cell_rect.right();
        // 8px 宽的命中带：鼠标压在分隔线附近 4px 都能找到，不会太难抓。
        let hit = Rect::from_min_max(Pos2::new(x - 4.0, top), Pos2::new(x + 4.0, bottom));
        let resp = ui.interact(
            hit,
            Id::unique(("table_col_resize", idx, ci)),
            Sense::drag(),
        );
        let dragging_ci = existing.as_ref().is_some_and(|d| d.boundary == ci);
        let hovered = resp.hovered();
        let dragging = resp.dragged() || dragging_ci;
        if hovered || dragging {
            ctx.set_cursor_icon(CursorIcon::ResizeColumn);
            out.active = true;
        }
        if resp.drag_started() {
            let press_x = ui
                .input(|i| {
                    i.pointer
                        .press_origin()
                        .or_else(|| resp.interact_pointer_pos())
                        .map(|p| p.x)
                })
                .unwrap_or(x);
            let state = TableColDrag {
                boundary: ci,
                press_x,
                start: col_widths.to_vec(),
                widths: col_widths.to_vec(),
            };
            ctx.data_mut(|d| d.insert_temp(id, state));
            ctx.set_cursor_icon(CursorIcon::ResizeColumn);
            out.active = true;
        }
        if hovered || dragging {
            let p = ui.painter();
            let glow_a = if dragging { 0.18 } else { 0.10 };
            p.rect_filled(
                Rect::from_min_max(Pos2::new(x - 3.5, top), Pos2::new(x + 3.5, bottom)),
                3.5,
                pal.alpha(pal.primary, glow_a),
            );
            p.rect_filled(
                Rect::from_min_max(Pos2::new(x - 1.0, top), Pos2::new(x + 1.0, bottom)),
                1.0,
                pal.alpha(pal.primary, if dragging { 1.0 } else { 0.78 }),
            );
            // 表头中间加一个小握把，让「这里能拖」更直观。
            let knob =
                Rect::from_center_size(Pos2::new(x, cell_rect.center().y), Vec2::new(4.0, 18.0));
            p.rect_filled(knob, 2.0, pal.primary);
        }
        if resp.drag_stopped()
            && let Some(mut state) = ctx.data(|d| d.get_temp::<TableColDrag>(id))
            && state.boundary == ci
            && let Some(px) = pointer_x
        {
            state.widths = resize_adjacent_columns(&state.start, ci, px - state.press_x);
            ctx.data_mut(|d| d.remove::<TableColDrag>(id));
            out.commit = Some(state.widths);
            out.active = true;
        }
    }
    // 兜底：指针已松开但没收到 drag_stopped（例如拖到窗口外松手），
    // 仍提交一次最终宽度并清掉拖拽状态，避免下一次帧继续沿用旧宽度。
    if !ctx.input(|i| i.pointer.primary_down())
        && let Some(mut state) = ctx.data(|d| d.get_temp::<TableColDrag>(id))
        && let Some(px) = pointer_x
    {
        state.widths = resize_adjacent_columns(&state.start, state.boundary, px - state.press_x);
        ctx.data_mut(|d| d.remove::<TableColDrag>(id));
        if out.commit.is_none() {
            out.commit = Some(state.widths);
        }
        out.active = true;
    }
    ctx.data_mut(|d| d.insert_temp(table_col_resize_busy_id(idx), out.active));
    out
}

/// 让同一行里的所有单元格矩形统一到该行的完整高度（最高单元格决定）。
///
/// egui 的 `Grid` 只保证下一行从最高的单元格之后开始，同行较矮的单元格
/// 自己的矩形仍只到自身内容底部：不补齐就会出现背景空缺、竖线在最后一行
/// 提前断掉、点击/选区只覆盖半行等问题。
pub fn normalize_table_row_rects(row_rects: &mut [Vec<Rect>]) {
    for row in row_rects.iter_mut() {
        let Some(top) = row.iter().map(|r| r.top()).reduce(f32::min) else {
            continue;
        };
        let Some(bottom) = row.iter().map(|r| r.bottom()).reduce(f32::max) else {
            continue;
        };
        for r in row.iter_mut() {
            r.min.y = top;
            r.max.y = bottom;
        }
    }
}

/// 表格内部分隔线 + 活动单元格描边（渲染态与编辑态共用）。
/// 行线从第二行顶部开始画（表头底线用 `line_strong`）；列线只在「全部框线」时画。
pub fn paint_table_grid_lines(
    painter: &egui::Painter,
    pal: &TablePalette,
    border: TableBorderStyle,
    row_rects: &[Vec<Rect>],
    active_cell: Option<(usize, usize)>,
) {
    let Some(first) = row_rects.first() else {
        return;
    };
    if first.is_empty() {
        return;
    }
    let left = first.first().map(|r| r.left()).unwrap_or(0.0);
    let right = first.last().map(|r| r.right()).unwrap_or(0.0);
    let grid_top = first
        .iter()
        .map(|r| r.top())
        .reduce(f32::min)
        .unwrap_or(0.0);
    // 最后一行可能只有部分单元格换行：底边取整行最高单元格的底边，
    // 否则列分隔线会在矮单元格的底边提前截断。
    let grid_bottom = row_rects
        .last()
        .map(|row| row.iter().map(|r| r.bottom()).fold(grid_top, f32::max))
        .unwrap_or(grid_top);
    if border != TableBorderStyle::Minimal {
        for i in 1..row_rects.len() {
            let Some(row) = row_rects.get(i) else {
                continue;
            };
            let Some(row_top) = row.iter().map(|r| r.top()).reduce(f32::min) else {
                continue;
            };
            let color = if i == 1 { pal.line_strong } else { pal.line };
            painter.line_segment(
                [Pos2::new(left, row_top), Pos2::new(right, row_top)],
                Stroke::new(1.0, color),
            );
        }
    }
    if border == TableBorderStyle::All {
        for cell in first.iter().skip(1) {
            let x = cell.left();
            painter.line_segment(
                [Pos2::new(x, grid_top), Pos2::new(x, grid_bottom)],
                Stroke::new(1.0, pal.line),
            );
        }
    }
    if let Some((r, c)) = active_cell
        && let Some(row) = row_rects.get(r)
        && let Some(rect) = row.get(c).copied()
    {
        let row_top = row
            .iter()
            .map(|x| x.top())
            .reduce(f32::min)
            .unwrap_or(rect.top());
        let row_bottom = row
            .iter()
            .map(|x| x.bottom())
            .reduce(f32::max)
            .unwrap_or(rect.bottom());
        let rect = Rect::from_min_max(
            Pos2::new(rect.left(), row_top),
            Pos2::new(rect.right(), row_bottom),
        );
        painter.rect_stroke(
            rect.shrink(1.0),
            0.0,
            Stroke::new(1.5, pal.alpha(pal.primary, 0.62)),
            StrokeKind::Inside,
        );
    }
}

/// 冻结表头覆盖层：表头滚出视口上沿时在 `clip_top` 处重画一条静态表头。
/// 返回覆盖层矩形（调用方可据此拦截误触底层单元格）；不满足冻结条件时返回 None。
#[allow(clippy::too_many_arguments)]
pub fn paint_table_sticky_header(
    ui: &mut Ui,
    theme: &Theme,
    pal: &TablePalette,
    border: TableBorderStyle,
    head_plain: &[String],
    aligns: &[Align],
    col_widths: &[f32],
    header_rect: Rect,
    clip_top: f32,
    active_cell: Option<(usize, usize)>,
) -> Option<Rect> {
    if col_widths.is_empty() || header_rect.width() <= 0.0 || header_rect.height() <= 0.0 {
        return None;
    }
    let sticky_rect = Rect::from_min_size(
        Pos2::new(header_rect.left(), clip_top),
        Vec2::new(header_rect.width(), header_rect.height()),
    );
    let p = ui.painter().clone();
    p.rect_filled(sticky_rect, 0.0, pal.paper);
    let ink = pal.head_ink();
    let font_size = crate::config::table_text_size(theme, &crate::config::table_display(ui.ctx()));
    let font = FontId::new(font_size, FontFamily::Name("markd-bold".into()));
    let mut x = sticky_rect.left();
    let mut galleys = Vec::with_capacity(col_widths.len());
    for (ci, w) in col_widths.iter().enumerate() {
        let cell_rect =
            Rect::from_min_size(Pos2::new(x, clip_top), Vec2::new(*w, sticky_rect.height()));
        let active_col = active_cell.map(|(_, c)| c) == Some(ci);
        let active_here = active_cell == Some((0, ci));
        let fill = table_cell_fill(pal, true, true, 0, active_here, false, active_col);
        p.rect_filled(cell_rect, 0.0, fill);
        let inner = (*w - 26.0).max(2.0);
        let text = head_plain.get(ci).cloned().unwrap_or_default();
        let mut job = LayoutJob::default();
        if text.trim().is_empty() {
            job.append(
                "—",
                0.0,
                TextFormat {
                    font_id: FontId::proportional(font_size),
                    color: pal.alpha(pal.muted, 0.5),
                    ..Default::default()
                },
            );
        } else {
            job.append(
                &text,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: ink,
                    ..Default::default()
                },
            );
        }
        job.wrap.max_width = inner;
        job.wrap.break_anywhere = true;
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let a = aligns.get(ci).copied().unwrap_or(Align::Left);
        let gx = match a {
            Align::Left => cell_rect.left() + 13.0,
            Align::Center => cell_rect.center().x - galley.size().x / 2.0,
            Align::Right => cell_rect.right() - 13.0 - galley.size().x,
        };
        let gy = cell_rect.center().y - galley.size().y / 2.0;
        galleys.push((galley, Pos2::new(gx, gy), ink));
        x += *w;
    }
    for (galley, pos, color) in galleys {
        p.galley(pos, galley, color);
    }
    p.line_segment(
        [sticky_rect.left_bottom(), sticky_rect.right_bottom()],
        Stroke::new(1.0, pal.line_strong),
    );
    if border == TableBorderStyle::All {
        let mut vx = sticky_rect.left();
        for w in col_widths.iter().take(col_widths.len().saturating_sub(1)) {
            vx += *w;
            p.line_segment(
                [
                    Pos2::new(vx, sticky_rect.top()),
                    Pos2::new(vx, sticky_rect.bottom()),
                ],
                Stroke::new(1.0, pal.line),
            );
        }
    }
    Some(sticky_rect)
}

/// 长表格折叠/展开入口：表格底部一条全宽可点区域。
/// 返回本帧是否点击；调用方负责切换展开状态并请求重绘。
#[allow(clippy::too_many_arguments)]
pub fn table_partial_footer(
    ui: &mut Ui,
    theme: &Theme,
    pal: &TablePalette,
    idx: usize,
    width: f32,
    total_rows: usize,
    shown_rows: usize,
    limit: usize,
    expanded: bool,
) -> bool {
    let hidden = total_rows.saturating_sub(shown_rows);
    let w = width.max(60.0);
    let h = 38.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hover = ui.ctx().animate_bool_with_time(
        Id::unique(("table_partial_hover", idx)),
        resp.hovered(),
        0.18,
    );
    let p = ui.painter();
    let base = pal.mix(pal.paper, pal.primary, if pal.dark { 0.035 } else { 0.022 });
    let fill = pal.mix(
        base,
        pal.primary,
        if pal.dark { 0.09 } else { 0.06 } * hover,
    );
    p.rect_filled(rect, 0.0, fill);
    p.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, pal.line),
    );
    let label = if expanded {
        format!("收起至前 {limit} 行")
    } else {
        format!("已折叠 {hidden} 行 · 展开全部")
    };
    let color = pal.mix(pal.muted, pal.primary, hover);
    let galley = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            label,
            FontId::proportional((theme.body * 0.86).max(11.0)),
            color,
        )
    });
    let text_w = galley.size().x;
    let arrow_w = 14.0;
    let gap = 7.0;
    let total_w = text_w + gap + arrow_w;
    let x0 = rect.center().x - total_w / 2.0;
    let ty = rect.center().y - galley.size().y / 2.0;
    p.galley(Pos2::new(x0, ty), galley, color);
    // 展开态箭头朝上，折叠态朝下；悬停轻微上下浮动。
    let cx = x0 + text_w + gap + arrow_w / 2.0;
    let cy = rect.center().y + if hover > 0.5 { 0.8 } else { 0.0 };
    let dir = if expanded { -1.0 } else { 1.0 };
    let stroke = Stroke::new(1.5, color);
    p.line_segment(
        [
            Pos2::new(cx - 3.6, cy - 2.2 * dir),
            Pos2::new(cx, cy + 2.0 * dir),
        ],
        stroke,
    );
    p.line_segment(
        [
            Pos2::new(cx, cy + 2.0 * dir),
            Pos2::new(cx + 3.6, cy - 2.2 * dir),
        ],
        stroke,
    );
    resp.clicked()
}

/// 表格外框圆角收口。
///
/// 单元格自身的底色与分隔线都是直角矩形，会覆盖 `Frame` 提前画好的圆角描边，
/// 让四个角看起来像虚线缺口。这里在所有子内容画完之后：
/// 1) 用页面底色把四个圆角之外的方形角盖掉（沿 16px 圆弧裁切）；
/// 2) 在最上层重新描一圈圆角外框，保证四角是完整、连续的圆角。
pub fn paint_table_rounded_frame(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    bg: Color32,
    stroke: Stroke,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let r = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    if r > 0.25 {
        let steps = 10usize;
        let mask = |points: Vec<Pos2>| {
            painter.add(Shape::Path(egui::epaint::PathShape {
                points,
                closed: true,
                fill: bg,
                stroke: Stroke::NONE.into(),
            }));
        };
        let arc = |cx: f32, cy: f32, start_deg: f32, end_deg: f32| -> Vec<Pos2> {
            (0..=steps)
                .map(|k| {
                    let a =
                        (start_deg + (end_deg - start_deg) * k as f32 / steps as f32).to_radians();
                    Pos2::new(cx + r * a.cos(), cy + r * a.sin())
                })
                .collect()
        };
        // 左上：左上角点 → 顶边切点 → 圆弧到左边切点 → 闭合。
        let mut tl = vec![rect.left_top()];
        tl.extend(arc(rect.left() + r, rect.top() + r, -90.0, -180.0));
        mask(tl);
        // 右上：右上角点 → 右边切点 → 圆弧到顶边切点 → 闭合。
        let mut tr = vec![rect.right_top()];
        tr.extend(arc(rect.right() - r, rect.top() + r, 0.0, -90.0));
        mask(tr);
        // 右下：右下角点 → 右边切点 → 圆弧到底边切点 → 闭合。
        let mut br = vec![rect.right_bottom()];
        br.extend(arc(rect.right() - r, rect.bottom() - r, 0.0, 90.0));
        mask(br);
        // 左下：左下角点 → 底边切点 → 圆弧到左边切点 → 闭合。
        let mut bl = vec![rect.left_bottom()];
        bl.extend(arc(rect.left() + r, rect.bottom() - r, 90.0, 180.0));
        mask(bl);
    }
    painter.rect_stroke(rect, r, stroke, StrokeKind::Inside);
}

#[cfg(test)]
mod hscroll_tests {
    use super::*;

    #[test]
    fn content_width_only_expands_over_five_columns_when_enabled() {
        assert!((table_scroll_content_width(800.0, 5, true) - 800.0).abs() < 0.01);
        assert!((table_scroll_content_width(800.0, 6, false) - 800.0).abs() < 0.01);
        let six = table_scroll_content_width(800.0, 6, true);
        assert!(six > 800.0, "6 列开启滚动后内容应比视口更宽：{six}");
        let eight = table_scroll_content_width(800.0, 8, true);
        assert!(
            eight > six,
            "列数越多内容应越宽，保证每列仍可读：six={six} eight={eight}"
        );
    }
}
