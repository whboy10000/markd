//! 表格快捷工具条与齿轮设置浮层。
//!
//! 渲染态与编辑态共用这一套绘制逻辑，颜色、尺寸和交互按
//! `table-block-preview.html` 对齐：顶部 44px 工具条（表格标签、+行/−行/+列/−列、
//! 对齐分段、复制、删除表格、设置齿轮）以及齿轮打开的 `.tbl-pop` 浮层。

use crate::ast::Align;
use crate::theme::{Theme, ThemeKind};
use crate::workspace::TableBorderStyle;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, CursorIcon, FontFamily, FontId, Id, Margin, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
use markd_ui_shared::TableOp;

pub const TABLE_BAR_VISIBLE_KEY: &str = "markd_table_bar_visible_v1";

pub fn table_bar_visible_id() -> Id {
    Id::unique(TABLE_BAR_VISIBLE_KEY)
}

/// 渲染层读取的「表格快捷工具条是否显示」开关；未注入时默认显示。
pub fn table_bar_visible(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(table_bar_visible_id()).unwrap_or(true))
}

pub fn set_table_bar_visible(ctx: &egui::Context, visible: bool) {
    ctx.data_mut(|d| d.insert_temp(table_bar_visible_id(), visible));
}

/// 渲染层读取的表格外观/行为配置；由 app 层从 `Config` 注入到 egui 临时数据。
/// 未注入时使用与 `Config::default()` 一致的默认值，方便渲染层单测直接跑。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableDisplayConfig {
    pub zebra: bool,
    pub border: TableBorderStyle,
    pub smart_width: bool,
    pub freeze_header: bool,
    pub partial_display: bool,
    pub partial_rows: usize,
}

impl Default for TableDisplayConfig {
    fn default() -> Self {
        Self {
            zebra: true,
            border: TableBorderStyle::All,
            smart_width: true,
            freeze_header: true,
            partial_display: true,
            partial_rows: 10,
        }
    }
}

pub fn table_display_id() -> Id {
    Id::unique("markd_table_display_v1")
}

pub fn table_display(ctx: &egui::Context) -> TableDisplayConfig {
    ctx.data(|d| {
        d.get_temp::<TableDisplayConfig>(table_display_id())
            .unwrap_or_default()
    })
}

pub fn set_table_display(ctx: &egui::Context, cfg: TableDisplayConfig) {
    ctx.data_mut(|d| d.insert_temp(table_display_id(), cfg));
}

/// 表格折叠时是否保留前 N 行预览（与代码块折叠同口径：关闭预览或行数不超过
/// 默认折叠行数时，整张表只留摘要栏）。
pub fn table_fold_is_partial(folded: bool, cfg: &TableDisplayConfig, total_rows: usize) -> bool {
    folded && cfg.partial_display && total_rows > cfg.partial_rows.clamp(1, 50)
}

/// 当前这张表实际要渲染多少数据行（不含表头）。
/// 未折叠时返回全部行；折叠态开启预览且行数超过默认折叠行数时保留前 N 行，
/// 否则收起全部数据行（只保留表头与折叠摘要栏）。
pub fn table_visible_data_rows_for(
    folded: bool,
    cfg: &TableDisplayConfig,
    total_rows: usize,
) -> usize {
    if !folded {
        total_rows
    } else if table_fold_is_partial(folded, cfg, total_rows) {
        cfg.partial_rows
            .clamp(1, 50)
            .min(total_rows.saturating_sub(1))
            .max(1)
    } else {
        0
    }
}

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
    let body_font = FontId::proportional(theme.body);
    let head_font = FontId::new(theme.body, FontFamily::Name("markd-bold".into()));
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
fn resize_adjacent_columns(start: &[f32], boundary: usize, delta: f32) -> Vec<f32> {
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
        if resp.drag_stopped() {
            if let Some(mut state) = ctx.data(|d| d.get_temp::<TableColDrag>(id))
                && state.boundary == ci
            {
                if let Some(px) = pointer_x {
                    state.widths = resize_adjacent_columns(&state.start, ci, px - state.press_x);
                }
                ctx.data_mut(|d| d.remove::<TableColDrag>(id));
                out.commit = Some(state.widths);
                out.active = true;
            }
        }
    }
    // 兜底：指针已松开但没收到 drag_stopped（例如拖到窗口外松手），
    // 仍提交一次最终宽度并清掉拖拽状态，避免下一次帧继续沿用旧宽度。
    if !ctx.input(|i| i.pointer.primary_down()) {
        if let Some(mut state) = ctx.data(|d| d.get_temp::<TableColDrag>(id)) {
            if let Some(px) = pointer_x {
                state.widths =
                    resize_adjacent_columns(&state.start, state.boundary, px - state.press_x);
            }
            ctx.data_mut(|d| d.remove::<TableColDrag>(id));
            if out.commit.is_none() {
                out.commit = Some(state.widths);
            }
            out.active = true;
        }
    }
    ctx.data_mut(|d| d.insert_temp(table_col_resize_busy_id(idx), out.active));
    out
}

/// 单元格底色：表头淡靛蓝、数据行可选斑马纹，再叠加当前行/列/活动格高亮。
/// 渲染态与编辑态共用，避免切换时颜色跳。
pub fn table_cell_fill(
    pal: &TablePalette,
    zebra: bool,
    is_head: bool,
    data_row: usize,
    active_here: bool,
    active_row: bool,
    active_col: bool,
) -> Color32 {
    let base = if is_head {
        pal.mix(pal.paper, pal.primary, if pal.dark { 0.09 } else { 0.065 })
    } else if zebra && data_row % 2 == 1 {
        pal.mix(pal.paper, pal.primary, if pal.dark { 0.035 } else { 0.022 })
    } else {
        pal.paper
    };
    if active_here {
        pal.mix(base, pal.primary, if is_head { 0.05 } else { 0.06 })
    } else if active_row {
        pal.mix(base, pal.primary, if is_head { 0.02 } else { 0.05 })
    } else if active_col {
        pal.mix(base, pal.primary, if is_head { 0.035 } else { 0.026 })
    } else {
        base
    }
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
        for k in 1..first.len() {
            let x = first[k].left();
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
    let font = FontId::new(theme.body, FontFamily::Name("markd-bold".into()));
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
                    font_id: FontId::proportional(theme.body),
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

fn copied_key(idx: usize) -> Id {
    Id::unique(("markd_table_copied_at", idx))
}

fn pop_key() -> Id {
    Id::unique("markd_table_pop_idx")
}

/// 参考页的浅色 / 深色调色板。
#[derive(Clone, Copy)]
pub struct TablePalette {
    pub dark: bool,
    pub card: Color32,
    pub paper: Color32,
    pub hover: Color32,
    pub pill: Color32,
    pub pill_line: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub ink: Color32,
    pub ink_soft: Color32,
    pub muted: Color32,
    pub primary: Color32,
    pub primary2: Color32,
    pub primary_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub green: Color32,
    pub green_soft: Color32,
    pub green_line: Color32,
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round().clamp(0.0, 255.0) as u8)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

impl TablePalette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                card: Color32::from_rgb(0x14, 0x1a, 0x2c),
                paper: Color32::from_rgb(0x11, 0x18, 0x27),
                hover: Color32::from_rgb(0x1c, 0x24, 0x3c),
                pill: Color32::from_rgb(0x1b, 0x23, 0x39),
                pill_line: rgba(255, 255, 255, 0.07),
                line: rgba(255, 255, 255, 0.105),
                line_strong: rgba(255, 255, 255, 0.20),
                ink: Color32::from_rgb(0xf1, 0xf4, 0xfc),
                ink_soft: Color32::from_rgb(0xba, 0xc5, 0xdf),
                muted: Color32::from_rgb(0x84, 0x91, 0xb2),
                primary: Color32::from_rgb(0x8b, 0x93, 0xff),
                primary2: Color32::from_rgb(0xa7, 0x8b, 0xfa),
                primary_soft: rgba(139, 147, 255, 0.13),
                danger: Color32::from_rgb(0xfb, 0x71, 0x85),
                danger_soft: rgba(251, 113, 133, 0.12),
                green: Color32::from_rgb(0x34, 0xd3, 0x99),
                green_soft: rgba(52, 211, 153, 0.13),
                green_line: rgba(52, 211, 153, 0.24),
            }
        } else {
            Self {
                dark,
                card: Color32::WHITE,
                paper: Color32::WHITE,
                hover: Color32::from_rgb(0xf4, 0xf6, 0xfd),
                pill: Color32::from_rgb(0xf1, 0xf3, 0xfa),
                pill_line: rgba(27, 34, 51, 0.07),
                line: rgba(27, 34, 51, 0.11),
                line_strong: rgba(27, 34, 51, 0.20),
                ink: Color32::from_rgb(0x15, 0x1c, 0x2d),
                ink_soft: Color32::from_rgb(0x44, 0x4f, 0x68),
                muted: Color32::from_rgb(0x75, 0x81, 0x99),
                primary: Color32::from_rgb(0x63, 0x66, 0xf1),
                primary2: Color32::from_rgb(0x8b, 0x5c, 0xf6),
                primary_soft: rgba(99, 102, 241, 0.10),
                danger: Color32::from_rgb(0xe1, 0x1d, 0x48),
                danger_soft: rgba(225, 29, 72, 0.08),
                green: Color32::from_rgb(0x05, 0x96, 0x69),
                green_soft: rgba(5, 150, 105, 0.10),
                green_line: rgba(5, 150, 105, 0.22),
            }
        }
    }

    pub fn mix(&self, a: Color32, b: Color32, t: f32) -> Color32 {
        mix(a, b, t)
    }

    pub fn alpha(&self, c: Color32, a: f32) -> Color32 {
        rgba(c.r(), c.g(), c.b(), a)
    }

    /// 表头文字：比普通次要正文略深，保证放大字号后仍清晰可辨。
    pub fn head_ink(&self) -> Color32 {
        self.mix(self.ink_soft, self.ink, 0.32)
    }
}

pub fn table_palette(theme: &Theme) -> TablePalette {
    TablePalette::new(theme.kind == ThemeKind::Dark)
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

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-bold".into()))
}

fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

fn text_size(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
}

fn paint_text(p: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32) -> Vec2 {
    let g = p.layout_no_wrap(text.to_owned(), font, color);
    let size = g.size();
    p.galley(pos, g, color);
    size
}

// ---------------- 图标（24 网格等比绘制） ----------------

fn gp(origin: Pos2, size: f32, x: f32, y: f32) -> Pos2 {
    origin + Vec2::new(x * size / 24.0, y * size / 24.0)
}

/// 图片图标：圆角相框 + 太阳圆点 + 山形折线，与代码块设置浮层的导出图标同形。
fn paint_image_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new((1.6 * s / 24.0).max(1.0), color);
    let frame = Rect::from_min_max(gp(o, s, 3.2, 4.8), gp(o, s, 20.8, 19.2));
    p.rect_stroke(frame, 2.6 * s / 24.0, sw, StrokeKind::Inside);
    p.circle_filled(gp(o, s, 8.6, 9.6), (1.7 * s / 24.0).max(1.0), color);
    p.add(egui::Shape::line(
        vec![
            gp(o, s, 4.4, 16.6),
            gp(o, s, 9.8, 12.0),
            gp(o, s, 13.2, 15.2),
            gp(o, s, 16.4, 12.4),
            gp(o, s, 19.6, 16.6),
        ],
        sw,
    ));
}

fn paint_table_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new((1.7 * s / 24.0).max(1.0), color);
    let body = Rect::from_min_max(gp(o, s, 4.0, 5.0), gp(o, s, 20.0, 19.0));
    p.rect_stroke(body, 2.0 * s / 24.0, sw, StrokeKind::Inside);
    p.line_segment([gp(o, s, 4.0, 10.0), gp(o, s, 20.0, 10.0)], sw);
    p.line_segment([gp(o, s, 4.0, 14.5), gp(o, s, 20.0, 14.5)], sw);
    p.line_segment([gp(o, s, 10.0, 10.0), gp(o, s, 10.0, 19.0)], sw);
}

/// 对齐图标：四条实心圆角横杠。坐标全部落在整数点上（16 网格里横杠厚 2、
/// 间距 2、上下各留 1），在 1x / 2x 屏上都按物理像素对齐，不会像细线那样
/// 被抗锯齿摊成半透明灰线而显得发虚。
fn paint_align_icon(p: &egui::Painter, rect: Rect, color: Color32, a: Align) {
    let ppp = p.pixels_per_point().max(1.0);
    let snap = |v: f32| (v * ppp).round() / ppp;
    let left = snap(rect.center().x) - 8.0;
    let top = snap(rect.center().y) - 8.0;
    let bar_h = 2.0;
    let r = 1.0;
    let (full0, full1) = (left + 2.0, left + 14.0);
    let (short0, short1) = match a {
        Align::Left => (left + 2.0, left + 9.0),
        Align::Center => (left + 4.5, left + 11.5),
        Align::Right => (left + 7.0, left + 14.0),
    };
    for row in 0..4 {
        let y = top + 1.0 + row as f32 * 4.0;
        let (x0, x1) = if row % 2 == 0 {
            (full0, full1)
        } else {
            (short0, short1)
        };
        p.rect_filled(
            Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + bar_h)),
            r,
            color,
        );
    }
}

/// 表格标题图标：上方一条实心圆角标题条 + 下方简洁的表格卡片轮廓与表头分隔线。
/// 去掉细密的三列网格线，小尺寸（14px）下仍然干净利落，不再糊成一团。
fn paint_caption_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height()).max(10.0);
    let o = rect.center() - Vec2::splat(s / 2.0);
    let unit = s / 24.0;
    // 顶部标题短条：实心圆角，宽窄适中。
    let bar = Rect::from_min_max(gp(o, s, 5.6, 3.2), gp(o, s, 18.4, 5.6));
    p.rect_filled(bar, 1.2 * unit, color);
    // 下方表格卡片外框：只留一条表头分隔线，告别拥挤的九宫格。
    let sw = Stroke::new((1.65 * unit).max(1.0), color);
    let frame = Rect::from_min_max(gp(o, s, 3.2, 8.6), gp(o, s, 20.8, 20.6));
    p.rect_stroke(frame, 2.8 * unit, sw, StrokeKind::Inside);
    let thin = Stroke::new((1.15 * unit).max(0.85), color);
    p.line_segment([gp(o, s, 4.2, 13.4), gp(o, s, 19.8, 13.4)], thin);
}

fn paint_pen_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new((1.25 * s / 16.0).max(0.9), color);
    let mut path = vec![
        gp(o, s, 3.0, 11.5),
        gp(o, s, 11.5, 3.0),
        gp(o, s, 13.6, 5.1),
        gp(o, s, 5.1, 13.6),
        gp(o, s, 3.0, 11.5),
    ];
    path.push(gp(o, s, 3.0, 11.5));
    p.add(Shape::line(path, sw));
    p.line_segment([gp(o, s, 10.4, 4.4), gp(o, s, 12.3, 6.3)], sw);
}

/// 表格卡片上方的可选标题：居中、加粗；悬停出现柔光胶囊与铅笔图标，点击进入编辑。
/// 返回 `Some((是否点击, 响应))`；标题为空时不占空间。
pub fn table_caption_ui(
    ui: &mut Ui,
    theme: &Theme,
    idx: usize,
    caption: &str,
    avail: f32,
) -> Option<(bool, egui::Response)> {
    let cap = caption.trim();
    if cap.is_empty() {
        return None;
    }
    let pal = table_palette(theme);
    let font_size = (theme.body - 3.0).max(12.0);
    let font = FontId::new(font_size, FontFamily::Name("markd-bold".into()));
    let mut job = LayoutJob::default();
    job.wrap.max_width = (avail - 24.0).max(40.0);
    job.append(
        cap,
        0.0,
        TextFormat {
            font_id: font,
            color: pal.ink,
            line_height: Some(font_size * 1.55),
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let total_h = galley.size().y + 4.0;
    let (area, _) = ui.allocate_exact_size(Vec2::new(avail, total_h), Sense::hover());
    let btn_w = (galley.size().x + 6.0 + 16.0 + 22.0).min(avail);
    let btn_rect = Rect::from_center_size(area.center(), Vec2::new(btn_w, total_h));
    let resp = ui.interact(area, Id::unique(("table_caption_hit", idx)), Sense::click());
    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let hovered_btn = hover_pos.is_some_and(|p| btn_rect.contains(p));
    if hovered_btn {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let amt = ui.ctx().animate_bool_with_time(
        Id::unique(("table_caption_hover", idx)),
        hovered_btn,
        0.16,
    );
    let p = ui.painter();
    if amt > 0.01 {
        p.rect_filled(btn_rect, 8.0, pal.alpha(pal.primary, 0.07 * amt));
        p.rect_stroke(
            btn_rect,
            8.0,
            Stroke::new(1.0, pal.alpha(pal.primary, 0.16 * amt)),
            StrokeKind::Inside,
        );
    }
    let group_w = galley.size().x + 6.0 + 16.0;
    let group_x = btn_rect.center().x - group_w / 2.0;
    p.galley(
        Pos2::new(group_x, btn_rect.center().y - galley.size().y / 2.0),
        galley.clone(),
        pal.ink,
    );
    if amt > 0.01 {
        paint_pen_icon(
            p,
            Rect::from_center_size(
                Pos2::new(group_x + galley.size().x + 6.0 + 8.0, btn_rect.center().y),
                Vec2::splat(16.0),
            ),
            pal.alpha(pal.primary, 0.85 * amt),
        );
    }
    let clicked = resp.clicked() && hover_pos.is_some_and(|p| btn_rect.contains(p));
    ui.add_space(9.0);
    Some((clicked, resp))
}

fn paint_copy_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    // 标准「复制」图标：右下前景纸张 + 左上后景纸张露出左边/顶边/底边，
    // 后景不画右边，避免和前景重叠出脏线。
    let s = rect.width().min(rect.height()).max(10.0);
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new((1.55 * s / 24.0).max(1.0), color);
    let radius = 2.0 * s / 24.0;
    let front = Rect::from_min_max(gp(o, s, 8.0, 8.0), gp(o, s, 21.0, 21.0));
    p.rect_stroke(front, radius, sw, StrokeKind::Inside);
    let back = vec![
        gp(o, s, 16.5, 4.0),
        gp(o, s, 5.5, 4.0),
        gp(o, s, 4.2, 4.4),
        gp(o, s, 3.4, 5.4),
        gp(o, s, 3.0, 6.8),
        gp(o, s, 3.0, 13.8),
        gp(o, s, 3.4, 15.2),
        gp(o, s, 4.2, 16.2),
        gp(o, s, 5.5, 16.5),
        gp(o, s, 8.0, 16.5),
    ];
    p.add(Shape::line(back, sw));
}

fn paint_check_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let r = rect;
    let a = Pos2::new(r.left() + r.width() * 0.18, r.top() + r.height() * 0.55);
    let b = Pos2::new(r.left() + r.width() * 0.42, r.top() + r.height() * 0.78);
    let c = Pos2::new(r.left() + r.width() * 0.84, r.top() + r.height() * 0.24);
    p.add(Shape::line(vec![a, b, c], Stroke::new(1.7, color)));
}

fn paint_trash_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new((1.5 * s / 24.0).max(1.05), color);
    p.line_segment([gp(o, s, 5.0, 7.0), gp(o, s, 19.0, 7.0)], sw);
    p.line_segment([gp(o, s, 9.5, 7.0), gp(o, s, 10.5, 4.5)], sw);
    p.line_segment([gp(o, s, 14.5, 7.0), gp(o, s, 13.5, 4.5)], sw);
    p.line_segment([gp(o, s, 6.5, 7.0), gp(o, s, 7.8, 20.0)], sw);
    p.line_segment([gp(o, s, 17.5, 7.0), gp(o, s, 16.2, 20.0)], sw);
    p.line_segment([gp(o, s, 7.8, 20.0), gp(o, s, 16.2, 20.0)], sw);
    p.line_segment([gp(o, s, 10.2, 10.5), gp(o, s, 10.6, 17.0)], sw);
    p.line_segment([gp(o, s, 13.8, 10.5), gp(o, s, 13.4, 17.0)], sw);
}

/// 表格折叠按钮图标：展开态双箭头向内（折叠），折叠态双箭头向外（展开）。
fn paint_fold_chevron_icon(p: &egui::Painter, rect: Rect, color: Color32, folded: bool) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    let stroke = Stroke::new(1.5, color);
    let half = 4.2_f32;
    let dy = 2.4_f32;
    let gap = 3.0_f32;
    // 向外展开时上箭头朝上、下箭头朝下；向内折叠时方向相反。
    let up = if folded { -1.0 } else { 1.0 };
    let top_y = cy - gap;
    let bot_y = cy + gap;
    p.line_segment(
        [
            Pos2::new(cx - half, top_y - up * dy),
            Pos2::new(cx, top_y + up * dy),
        ],
        stroke,
    );
    p.line_segment(
        [
            Pos2::new(cx, top_y + up * dy),
            Pos2::new(cx + half, top_y - up * dy),
        ],
        stroke,
    );
    p.line_segment(
        [
            Pos2::new(cx - half, bot_y + up * dy),
            Pos2::new(cx, bot_y - up * dy),
        ],
        stroke,
    );
    p.line_segment(
        [
            Pos2::new(cx, bot_y - up * dy),
            Pos2::new(cx + half, bot_y + up * dy),
        ],
        stroke,
    );
}

fn paint_gear_icon(p: &egui::Painter, rect: Rect, color: Color32, angle: f32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    let sw = Stroke::new(1.45, color);
    p.circle_stroke(c, r * 0.34, sw);
    p.circle_stroke(c, r * 0.56, sw);
    for i in 0..8 {
        let a = angle + i as f32 * std::f32::consts::TAU / 8.0;
        let d = Vec2::new(a.cos(), a.sin());
        p.line_segment(
            [c + d * (r * 0.58), c + d * (r * 0.88)],
            Stroke::new(1.7, color),
        );
    }
}

fn paint_info_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    let sw = Stroke::new(1.35, color);
    p.circle_stroke(c, r * 0.78, sw);
    p.line_segment(
        [c + Vec2::new(0.0, r * 0.08), c + Vec2::new(0.0, r * 0.5)],
        sw,
    );
    p.circle_filled(c - Vec2::new(0.0, r * 0.32), 0.95, color);
}

fn paint_arrow_right(p: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let h = rect.height() * 0.28;
    let w = rect.width() * 0.30;
    p.line_segment(
        [c + Vec2::new(-w, -h), c + Vec2::new(w, 0.0)],
        Stroke::new(1.4, color),
    );
    p.line_segment(
        [c + Vec2::new(-w, h), c + Vec2::new(w, 0.0)],
        Stroke::new(1.4, color),
    );
}

// ---------------- 工具条交互 ----------------

#[derive(Clone, Copy)]
pub enum TableBarIcon {
    None,
    Copy,
    Check,
    Trash,
}

pub struct TableBarParams<'a> {
    pub idx: usize,
    /// 总行数（含表头）
    pub rows: usize,
    pub cols: usize,
    /// 当前活动单元格（行号含表头）
    pub active: Option<(usize, usize)>,
    /// 当前是否通过拖选覆盖了整张表（含表头与全部列）。
    /// 整表选中时对齐按钮作用于整表，而不是仍被活动单元格锁到某一列。
    pub whole_table_selected: bool,
    pub aligns: &'a [Align],
    pub show_bar: bool,
    /// 表格当前是否有标题（「标题」按钮高亮与提示用）
    pub has_caption: bool,
    /// 表格当前标题文本（标题按钮悬停提示用）
    pub caption: &'a str,
    /// 当前表格是否处于折叠态（右上角折叠按钮显示「展开」/「折叠」）。
    pub folded: bool,
}

#[derive(Default)]
pub struct TableBarOut {
    pub op: Option<TableOp>,
    pub copy: bool,
    pub edit_caption: bool,
    pub delete: bool,
    pub set_show: Option<bool>,
    pub open_settings: bool,
    /// 齿轮浮层里点了「导出 CSV」。
    pub export_csv: bool,
    /// 齿轮浮层里点了「导入 CSV」。
    pub import_csv: bool,
    /// 齿轮浮层里点了「表格转图片」的导出按钮。
    pub export_image: bool,
    /// 右上角折叠按钮被点击：请求切换当前表格折叠态。
    pub toggle_fold: bool,
    /// 齿轮浮层里切换了「折叠时保留预览」。
    pub set_fold_preview: Option<bool>,
    /// 齿轮浮层里修改了表格折叠预览行数。
    pub set_fold_rows: Option<usize>,
    /// 齿轮浮层里点了「折叠全部表格 / 展开全部表格」。
    pub fold_all_tables: Option<bool>,
    pub notify: Option<String>,
    /// 本帧工具条占用的矩形（点击它不应清掉表格选区）。
    pub bar_rect: Option<egui::Rect>,
}

pub use markd_ui_shared::{TABLE_BAR_RECT_KEY, table_bar_rect_id};

fn interact_btn(ui: &mut Ui, rect: Rect, id: Id, enabled: bool, tip: &str) -> (bool, bool) {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        resp.clone().on_hover_text(tip);
    } else if !enabled && resp.hovered() {
        resp.clone().on_hover_text(tip);
    }
    (enabled && resp.hovered(), enabled && resp.clicked())
}

fn paint_btn_bg(
    p: &egui::Painter,
    rect: Rect,
    pal: &TablePalette,
    hovered: bool,
    active_accent: Option<Color32>,
) {
    if let Some(c) = active_accent {
        p.rect_filled(rect, 8.0, c);
    } else if hovered {
        p.rect_filled(rect, 8.0, pal.hover);
        p.rect_stroke(rect, 8.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
    }
}

#[derive(Clone, Copy, Default)]
struct TableEdgePlusState {
    row: Option<usize>,
    col: Option<usize>,
    row_a: f32,
    col_a: f32,
}

fn paint_edge_plus(p: &egui::Painter, pal: &TablePalette, center: Pos2, alpha: f32, hovered: bool) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.01 {
        return;
    }
    let r = (9.5 + if hovered { 1.0 } else { 0.0 }) * (0.82 + 0.18 * a);
    let fill = if hovered { pal.primary2 } else { pal.primary };
    // 柔和投影 + 纸色描边环，和表格圆角外框分开层次。
    p.circle_filled(
        center + Vec2::new(0.0, 1.8),
        r + 1.4,
        Color32::from_rgba_unmultiplied(0, 0, 0, (42.0 * a) as u8),
    );
    let ring = if pal.dark {
        Color32::from_rgb(0x22, 0x2b, 0x44)
    } else {
        Color32::WHITE
    };
    p.circle_filled(center, r + 1.7, pal.alpha(ring, a));
    if hovered {
        p.circle_stroke(
            center,
            r + 3.2,
            Stroke::new(2.0, pal.alpha(pal.primary, 0.20 * a)),
        );
    }
    p.circle_filled(center, r, pal.alpha(fill, a));
    p.circle_stroke(
        center,
        r,
        Stroke::new(1.0, pal.alpha(Color32::WHITE, 0.32 * a)),
    );
    let white = pal.alpha(Color32::WHITE, a);
    p.rect_filled(
        Rect::from_center_size(center, Vec2::new(9.0, 2.1)),
        1.05,
        white,
    );
    p.rect_filled(
        Rect::from_center_size(center, Vec2::new(2.1, 9.0)),
        1.05,
        white,
    );
}

/// 表格边缘的悬浮加号：
/// - 悬停在某一行（含左侧留白 / 冻结表头）时，行左侧浮现紫色 `+`，点击在**该行下方**插入一行；
/// - 悬停在表头某列上沿时，列顶部浮现 `+`，点击在**该列右侧**插入一列。
///
/// 返回本帧点击产生的 [`TableOp`]；渲染态与编辑态共用，保证两套表格交互一致。
pub fn table_edge_plus_menu(
    ui: &mut Ui,
    theme: &Theme,
    pal: &TablePalette,
    idx: usize,
    row_rects: &[Vec<Rect>],
    sticky_header: Option<Rect>,
) -> Option<TableOp> {
    let first_row = row_rects.first()?;
    if first_row.is_empty() {
        return None;
    }
    let cols = first_row.len();
    let Some(last_cell) = first_row.last() else {
        return None;
    };
    let actual_header = Rect::from_min_max(
        Pos2::new(first_row[0].left(), first_row[0].top()),
        Pos2::new(last_cell.right(), first_row[0].bottom()),
    );
    let header = sticky_header.unwrap_or(actual_header);
    let left = actual_header.left();
    let right = actual_header.right();
    let clip = ui.clip_rect();
    let pointer = ui
        .ctx()
        .input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()));

    let mut target_row: Option<usize> = None;
    let mut target_col: Option<usize> = None;
    if let Some(p) = pointer {
        if sticky_header.is_some_and(|sr| sr.contains(p)) {
            target_row = Some(0);
        } else if p.x >= left - 36.0 && p.x <= right + 1.0 {
            for (ri, rects) in row_rects.iter().enumerate() {
                if let Some(r) = rects.first()
                    && p.y >= r.top()
                    && p.y <= r.bottom()
                {
                    target_row = Some(ri);
                    break;
                }
            }
        }
        if p.x >= left && p.x <= right && p.y >= header.top() - 18.0 && p.y <= header.bottom() {
            for (ci, r) in first_row.iter().enumerate() {
                if p.x >= r.left() && p.x <= r.right() {
                    target_col = Some(ci);
                    break;
                }
            }
        }
    }

    let key = Id::unique(("table_edge_plus_state", idx));
    let mut st = ui
        .ctx()
        .data(|d| d.get_temp::<TableEdgePlusState>(key))
        .unwrap_or_default();
    if let Some(ri) = target_row {
        st.row = Some(ri);
    }
    if let Some(ci) = target_col {
        st.col = Some(ci);
    }
    if st.row.is_some_and(|r| r >= row_rects.len()) {
        st.row = None;
        st.row_a = 0.0;
    }
    if st.col.is_some_and(|c| c >= cols) {
        st.col = None;
        st.col_a = 0.0;
    }
    let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.001, 0.05);
    let k = 1.0 - (-dt / 0.055).exp();
    let mut animating = false;
    for (a, on) in [
        (&mut st.row_a, target_row.is_some()),
        (&mut st.col_a, target_col.is_some()),
    ] {
        let target = if on { 1.0 } else { 0.0 };
        *a += (target - *a) * k;
        if !on && *a < 0.01 {
            *a = 0.0;
        }
        if (*a - target).abs() > 0.005 {
            animating = true;
        }
    }
    if st.row_a <= 0.0 {
        st.row = None;
    }
    if st.col_a <= 0.0 {
        st.col = None;
    }
    if animating {
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, st));

    let p = ui.painter().clone();
    let mut clicked: Option<TableOp> = None;

    if let Some(ri) = st.row
        && st.row_a > 0.01
        && let Some(rects) = row_rects.get(ri)
        && let Some(r0) = rects.first()
    {
        if r0.bottom() > clip.top() + 1.0 && r0.top() < clip.bottom() - 1.0 {
            let a = st.row_a;
            // 行左缘亮起一条紫色细条，明确「将插到这一行下方」。
            let guide = Rect::from_min_size(
                Pos2::new(r0.left() + 1.2, r0.top() + 1.5),
                Vec2::new(2.6, (r0.height() - 3.0).max(2.0)),
            );
            p.rect_filled(guide, 1.3, pal.alpha(pal.primary, 0.55 * a));
            let center = Pos2::new((r0.left() - 19.0).max(clip.left() + 11.0), r0.center().y);
            let btn_rect = Rect::from_center_size(center, Vec2::splat(22.0));
            let resp = ui.interact(
                btn_rect,
                Id::unique(("table_edge_row_plus", idx)),
                Sense::click(),
            );
            let hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            paint_edge_plus(&p, pal, center, a, hovered);
            if resp.clicked() {
                clicked = Some(TableOp::InsertRow(ri));
            }
        }
    }

    if let Some(ci) = st.col
        && st.col_a > 0.01
        && let Some(cell) = first_row.get(ci)
    {
        if header.bottom() > clip.top() + 1.0 && header.top() < clip.bottom() + 1.0 {
            let a = st.col_a;
            // 列表头亮起一条紫色细线。
            let guide = Rect::from_min_size(
                Pos2::new(cell.left() + 1.5, header.top() + 1.0),
                Vec2::new((cell.width() - 3.0).max(2.0), 2.6),
            );
            p.rect_filled(guide, 1.3, pal.alpha(pal.primary, 0.55 * a));
            let center = Pos2::new(cell.center().x, header.top().max(clip.top() + 11.0));
            let btn_rect = Rect::from_center_size(center, Vec2::splat(22.0));
            let resp = ui.interact(
                btn_rect,
                Id::unique(("table_edge_col_plus", idx)),
                Sense::click(),
            );
            let hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            paint_edge_plus(&p, pal, center, a, hovered);
            if resp.clicked() {
                clicked = Some(TableOp::InsertCol(ci));
            }
        }
    }

    let _ = theme;
    clicked
}

/// 绘制顶部快捷工具条，返回这一帧产生的操作。
pub fn table_bar(ui: &mut Ui, theme: &Theme, params: TableBarParams<'_>) -> TableBarOut {
    let pal = TablePalette::new(theme.kind == ThemeKind::Dark);
    let ctx = ui.ctx().clone();
    let mut out = TableBarOut::default();
    let pop_key = pop_key();
    if !params.show_bar {
        if ctx.data(|d| d.get_temp::<usize>(pop_key)) == Some(params.idx) {
            ctx.data_mut(|d| d.remove::<usize>(pop_key));
        }
        ctx.data_mut(|d| d.remove::<egui::Rect>(table_bar_rect_id()));
        return out;
    }
    let width = ui.available_width().max(360.0);
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::hover());
    out.bar_rect = Some(bar_rect);
    ctx.data_mut(|d| d.insert_temp(table_bar_rect_id(), bar_rect));
    let p = ui.painter().clone();
    let bar_fill = mix(pal.card, pal.primary, if pal.dark { 0.045 } else { 0.035 });
    p.rect_filled(
        bar_rect,
        CornerRadius {
            nw: 16,
            ne: 16,
            sw: 0,
            se: 0,
        },
        bar_fill,
    );
    p.line_segment(
        [
            Pos2::new(bar_rect.left(), bar_rect.bottom() - 0.5),
            Pos2::new(bar_rect.right(), bar_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, pal.line),
    );

    let cy = bar_rect.center().y;
    let btn_font = bold(11.5);
    let mut x = bar_rect.left() + 10.0;

    // 表格标签
    let lead_icon = Rect::from_center_size(Pos2::new(x + 9.5, cy), Vec2::splat(15.0));
    paint_table_icon(&p, lead_icon, pal.ink_soft);
    let lead_g = p.layout_no_wrap("表格".to_owned(), bold(11.0), pal.ink_soft);
    p.galley(
        Pos2::new(x + 22.0, cy - lead_g.size().y / 2.0),
        lead_g.clone(),
        pal.ink_soft,
    );
    x += 22.0 + lead_g.size().x + 6.0;

    // 分隔条
    let sep = |x: &mut f32| {
        p.line_segment(
            [Pos2::new(*x + 5.5, cy - 7.5), Pos2::new(*x + 5.5, cy + 7.5)],
            Stroke::new(1.0, pal.line_strong),
        );
        *x += 11.0;
    };
    sep(&mut x);
    x += 4.0;

    let active = params
        .active
        .filter(|(r, c)| *r < params.rows && *c < params.cols);
    let active_col = active.map(|(_, c)| c);
    let data_rows = params.rows.saturating_sub(1);

    // 加行 / 减行、加列 / 减列各装进一个盒子：盒高 30、圆角 10 与右侧
    // 对齐控件一致；盒内两个按钮用竖线分隔，两盒之间也沿用竖线分隔。
    let row_add_tip = if active.is_some_and(|(r, _)| r >= 1) {
        "在当前行下方插入一行（Ctrl/Cmd+Enter 在末尾新增一行）"
    } else {
        "在表格末尾插入一行（Ctrl/Cmd+Enter）"
    };
    let row_del_tip = if data_rows <= 1 {
        "至少保留一行数据"
    } else if active.is_some_and(|(r, _)| r >= 1) {
        "删除当前行（未选中时删除最后一行）"
    } else {
        "删除最后一行数据"
    };
    let col_add_tip = if active.is_some() {
        "在当前列右侧插入一列（Ctrl/Cmd+Shift+Enter 在末尾新增一列）"
    } else {
        "在表格右侧插入一列（Ctrl/Cmd+Shift+Enter）"
    };
    let col_del_tip = if params.cols <= 1 {
        "至少保留一列数据"
    } else if active.is_some() {
        "删除当前列（未选中时删除最后一列）"
    } else {
        "删除最后一列"
    };

    const OP_BOX_W: f32 = 100.0;
    const OP_BOX_H: f32 = 30.0;
    let draw_op_pair = |ui: &mut Ui,
                        x: f32,
                        key: &str,
                        signs: [&str; 2],
                        labels: [&str; 2],
                        enabled: [bool; 2],
                        tips: [&str; 2]|
     -> [bool; 2] {
        let box_rect = Rect::from_min_size(
            Pos2::new(x, cy - OP_BOX_H / 2.0),
            Vec2::new(OP_BOX_W, OP_BOX_H),
        );
        p.rect_filled(box_rect, 10.0, pal.pill);
        p.rect_stroke(
            box_rect,
            10.0,
            Stroke::new(1.0, pal.pill_line),
            StrokeKind::Inside,
        );
        let pad = 3.0;
        let sep_x = box_rect.left() + pad + (OP_BOX_W - pad * 2.0 - 1.0) / 2.0 + 0.5;
        p.line_segment(
            [Pos2::new(sep_x, cy - 6.5), Pos2::new(sep_x, cy + 6.5)],
            Stroke::new(1.0, pal.pill_line),
        );
        let btn_w = (OP_BOX_W - pad * 2.0 - 1.0) / 2.0;
        let mut clicked = [false; 2];
        for i in 0..2 {
            let rect = Rect::from_min_size(
                Pos2::new(box_rect.left() + pad + i as f32 * (btn_w + 1.0), cy - 12.0),
                Vec2::new(btn_w, 24.0),
            );
            let id = Id::unique(("tbl_bar_op", params.idx, key, i));
            let (hovered, click) = interact_btn(ui, rect, id, enabled[i], tips[i]);
            paint_btn_bg(&p, rect, &pal, hovered, None);
            let dim = if enabled[i] { 1.0 } else { 0.34 };
            let mut job = LayoutJob::default();
            job.append(
                signs[i],
                0.0,
                TextFormat {
                    font_id: bold(13.0),
                    color: pal.alpha(pal.primary, dim),
                    ..Default::default()
                },
            );
            job.append(
                &format!(" {}", labels[i]),
                0.0,
                TextFormat {
                    font_id: btn_font.clone(),
                    color: if enabled[i] {
                        pal.ink_soft
                    } else {
                        pal.alpha(pal.ink_soft, 0.34)
                    },
                    ..Default::default()
                },
            );
            let g = p.layout_job(job);
            p.galley(
                Pos2::new(rect.center().x - g.size().x / 2.0, cy - g.size().y / 2.0),
                g,
                pal.ink_soft,
            );
            clicked[i] = click;
        }
        clicked
    };

    let row_clicked = draw_op_pair(
        ui,
        x,
        "row",
        ["+", "−"],
        ["行", "行"],
        [true, data_rows > 1],
        [row_add_tip, row_del_tip],
    );
    x += OP_BOX_W;
    sep(&mut x);
    x += 4.0;
    let col_clicked = draw_op_pair(
        ui,
        x,
        "col",
        ["+", "−"],
        ["列", "列"],
        [true, params.cols > 1],
        [col_add_tip, col_del_tip],
    );
    x += OP_BOX_W;
    sep(&mut x);
    x += 4.0;

    if row_clicked[0] {
        let target = active
            .filter(|(r, _)| *r >= 1)
            .map(|(r, _)| r)
            .unwrap_or(data_rows);
        out.op = Some(TableOp::InsertRow(target));
        out.notify = Some("已插入一行".to_string());
    }
    if row_clicked[1] {
        let target = active
            .filter(|(r, _)| *r >= 1)
            .map(|(r, _)| r)
            .unwrap_or(data_rows);
        out.op = Some(TableOp::DeleteRow(target));
        out.notify = Some("已删除一行".to_string());
    }
    if col_clicked[0] {
        let target = active_col
            .unwrap_or(params.cols.saturating_sub(1))
            .min(params.cols.saturating_sub(1));
        out.op = Some(TableOp::InsertCol(target));
        out.notify = Some("已在右侧插入一列".to_string());
    }
    if col_clicked[1] {
        let target = active_col
            .unwrap_or(params.cols.saturating_sub(1))
            .min(params.cols.saturating_sub(1));
        out.op = Some(TableOp::DeleteCol(target));
        out.notify = Some("已删除一列".to_string());
    }

    // 对齐分段控件：整张表被拖选时，即使活动单元格还停在第一列，
    // 对齐操作也必须落到整表（否则用户全选后点「居中」只有一列生效）。
    let align_col = if params.whole_table_selected {
        None
    } else {
        active_col
    };
    let current_align = align_col
        .and_then(|c| params.aligns.get(c).copied())
        .or_else(|| params.aligns.first().copied())
        .unwrap_or(Align::Left);
    let align_entries = [
        (Align::Left, "左对齐"),
        (Align::Center, "居中"),
        (Align::Right, "右对齐"),
    ];
    // 只留图标：三个 30×24 的等宽按钮，图标 16pt 居中；悬停提示仍带文字说明。
    let gap = 2.0;
    let btn_w = 30.0;
    let btn_h = 24.0;
    let seg_w = 3.0 + 3.0 + btn_w * align_entries.len() as f32 + gap * 2.0;
    let seg_rect = Rect::from_min_size(Pos2::new(x, cy - 15.0), Vec2::new(seg_w, 30.0));
    p.rect_filled(seg_rect, 10.0, pal.pill);
    p.rect_stroke(
        seg_rect,
        10.0,
        Stroke::new(1.0, pal.pill_line),
        StrokeKind::Inside,
    );
    let mut ax = x + 3.0;
    for (i, (al, toast_label)) in align_entries.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(ax, cy - btn_h / 2.0), Vec2::new(btn_w, btn_h));
        ax += btn_w + gap;
        let selected = current_align == *al;
        let id = Id::unique(("tbl_bar_align", params.idx, i));
        let tip = if align_col.is_some() {
            format!("{toast_label}（当前列）")
        } else {
            format!("{toast_label}（整表）")
        };
        let (hovered, clicked) = interact_btn(ui, r, id, true, &tip);
        if selected {
            let fill = if pal.dark {
                Color32::from_rgb(0x22, 0x2b, 0x47)
            } else {
                Color32::WHITE
            };
            let stroke = if pal.dark {
                rgba(255, 255, 255, 0.08)
            } else {
                pal.pill_line
            };
            p.rect_filled(r, 8.0, fill);
            p.rect_stroke(r, 8.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
        } else if hovered {
            p.rect_filled(r, 8.0, pal.hover);
        }
        let color = if selected {
            pal.primary
        } else if hovered {
            pal.ink
        } else {
            pal.ink_soft
        };
        paint_align_icon(
            &p,
            Rect::from_center_size(r.center(), Vec2::splat(16.0)),
            color,
            *al,
        );
        if clicked {
            if let Some(col) = align_col {
                out.op = Some(TableOp::SetAlignCol(col, *al));
                out.notify = Some(format!("第 {} 列已设为{}", col + 1, toast_label));
            } else {
                out.op = Some(TableOp::SetAlign(*al));
                out.notify = Some(format!("整表已设为{}", toast_label));
            }
        }
    }
    x = seg_rect.right() + 4.0;

    // 右侧按钮从右向左排：齿轮、删除、复制、标题。
    // 统一内边距、图标尺寸与按钮间距：四个按钮的视觉间距完全等距，
    // 不再因为标题按钮单独带紫底而显得疏密不一。
    const RIGHT_BTN_GAP: f32 = 4.0;
    const RIGHT_BTN_PAD_X: f32 = 7.0;
    const RIGHT_ICON_SIZE: f32 = 14.0;
    const RIGHT_ICON_TEXT_GAP: f32 = 5.0;
    // 齿轮盒宽 28、图标 14，单边恰好也是 7px，与带文字按钮的内容间距完全一致。
    const GEAR_W: f32 = 28.0;
    let right_btn_w = |label_w: f32| {
        RIGHT_BTN_PAD_X + RIGHT_ICON_SIZE + RIGHT_ICON_TEXT_GAP + label_w + RIGHT_BTN_PAD_X
    };
    let right_content_x = |rect: Rect| -> f32 {
        rect.left() + RIGHT_BTN_PAD_X + RIGHT_ICON_SIZE + RIGHT_ICON_TEXT_GAP
    };
    let right_icon_center_x =
        |rect: Rect| -> f32 { rect.left() + RIGHT_BTN_PAD_X + RIGHT_ICON_SIZE * 0.5 };
    let copy_font = btn_font.clone();
    let now = ctx.input(|i| i.time);
    let copied = ctx
        .data(|d| d.get_temp::<f64>(copied_key(params.idx)))
        .is_some_and(|t| now - t < 1.5);
    if copied {
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
    // 复制按钮按当前文案量宽：平时「复制」不额外预留「已复制」的宽度，
    // 否则会把复制与删除之间的间距撑大 12px，四个按钮看起来疏密不均。
    let copy_label_w = text_size(ui, if copied { "已复制" } else { "复制" }, &copy_font);
    let copy_w = right_btn_w(copy_label_w);
    let del_w = right_btn_w(text_size(ui, "删除", &copy_font));
    let cap_w = right_btn_w(text_size(ui, "标题", &copy_font));
    let fold_label = if params.folded { "展开" } else { "折叠" };
    let fold_w = right_btn_w(text_size(ui, fold_label, &copy_font));
    let gear_w = GEAR_W;
    let gear_rect = Rect::from_min_size(
        Pos2::new(bar_rect.right() - 9.0 - gear_w, cy - 14.0),
        Vec2::new(gear_w, 28.0),
    );
    let del_rect = Rect::from_min_size(
        Pos2::new(gear_rect.left() - RIGHT_BTN_GAP - del_w, cy - 14.0),
        Vec2::new(del_w, 28.0),
    );
    let copy_rect = Rect::from_min_size(
        Pos2::new(del_rect.left() - RIGHT_BTN_GAP - copy_w, cy - 14.0),
        Vec2::new(copy_w, 28.0),
    );
    let cap_rect = Rect::from_min_size(
        Pos2::new(copy_rect.left() - RIGHT_BTN_GAP - cap_w, cy - 14.0),
        Vec2::new(cap_w, 28.0),
    );
    let fold_rect = Rect::from_min_size(
        Pos2::new(cap_rect.left() - RIGHT_BTN_GAP - fold_w, cy - 14.0),
        Vec2::new(fold_w, 28.0),
    );

    // 折叠按钮：与代码块一致，点击切换当前表格的折叠 / 展开态。
    let fold_id = Id::unique(("tbl_bar_fold", params.idx));
    let fold_cfg = table_display(&ctx);
    let fold_tip = if params.folded {
        "展开表格（显示全部数据行）".to_string()
    } else if fold_cfg.partial_display {
        format!(
            "折叠表格（保留前 {} 行预览）",
            fold_cfg.partial_rows.clamp(1, 50)
        )
    } else {
        "折叠表格（收起全部数据行）".to_string()
    };
    let (fold_hover, fold_click) = interact_btn(ui, fold_rect, fold_id, true, &fold_tip);
    paint_btn_bg(&p, fold_rect, &pal, fold_hover, None);
    let fold_color = if fold_hover { pal.ink } else { pal.ink_soft };
    paint_fold_chevron_icon(
        &p,
        Rect::from_center_size(
            Pos2::new(right_icon_center_x(fold_rect), cy),
            Vec2::splat(RIGHT_ICON_SIZE),
        ),
        fold_color,
        params.folded,
    );
    let fold_g = p.layout_no_wrap(fold_label.to_owned(), copy_font.clone(), fold_color);
    p.galley(
        Pos2::new(right_content_x(fold_rect), cy - fold_g.size().y / 2.0),
        fold_g,
        fold_color,
    );
    if fold_click {
        out.toggle_fold = true;
    }

    // 标题按钮：与复制 / 删除使用同一套中性底色和悬停反馈（不再常驻紫底），
    // 点击弹出添加 / 编辑 / 移除标题弹窗。
    let cap_id = Id::unique(("tbl_bar_caption", params.idx));
    let cap_tip = if params.has_caption {
        format!("编辑表格标题：{}", params.caption)
    } else {
        "设置表格标题（可选，居中显示在表格上方）".to_string()
    };
    let (cap_hover, cap_click) = interact_btn(ui, cap_rect, cap_id, true, &cap_tip);
    paint_btn_bg(&p, cap_rect, &pal, cap_hover, None);
    let cap_color = if cap_hover { pal.ink } else { pal.ink_soft };
    paint_caption_icon(
        &p,
        Rect::from_center_size(
            Pos2::new(right_icon_center_x(cap_rect), cy),
            Vec2::splat(RIGHT_ICON_SIZE),
        ),
        cap_color,
    );
    let cap_g = p.layout_no_wrap("标题".to_owned(), copy_font.clone(), cap_color);
    p.galley(
        Pos2::new(right_content_x(cap_rect), cy - cap_g.size().y / 2.0),
        cap_g,
        cap_color,
    );
    if cap_click {
        out.edit_caption = true;
    }

    if x < copy_rect.left() {
        // 左侧空间充足时保持自然间距；不足时直接紧挨，不做挤压变形。
    }

    // 复制
    let copy_id = Id::unique(("tbl_bar_copy", params.idx));
    let (copy_hover, copy_click) = interact_btn(
        ui,
        copy_rect,
        copy_id,
        true,
        if copied {
            "已复制"
        } else {
            "复制表格内容（含表头）"
        },
    );
    if copied {
        p.rect_filled(copy_rect, 8.0, pal.green_soft);
        p.rect_stroke(
            copy_rect,
            8.0,
            Stroke::new(1.0, pal.green_line),
            StrokeKind::Inside,
        );
        paint_check_icon(
            &p,
            Rect::from_center_size(
                Pos2::new(right_icon_center_x(copy_rect), cy),
                Vec2::splat(RIGHT_ICON_SIZE),
            ),
            pal.green,
        );
        let g = p.layout_no_wrap("已复制".to_owned(), copy_font.clone(), pal.green);
        p.galley(
            Pos2::new(right_content_x(copy_rect), cy - g.size().y / 2.0),
            g,
            pal.green,
        );
    } else {
        let copy_color = if copy_hover { pal.ink } else { pal.ink_soft };
        paint_btn_bg(&p, copy_rect, &pal, copy_hover, None);
        paint_copy_icon(
            &p,
            Rect::from_center_size(
                Pos2::new(right_icon_center_x(copy_rect), cy),
                Vec2::splat(RIGHT_ICON_SIZE),
            ),
            copy_color,
        );
        let g = p.layout_no_wrap("复制".to_owned(), copy_font.clone(), copy_color);
        p.galley(
            Pos2::new(right_content_x(copy_rect), cy - g.size().y / 2.0),
            g,
            copy_color,
        );
    }
    if copy_click && !copied {
        ctx.data_mut(|d| d.insert_temp(copied_key(params.idx), now));
        out.copy = true;
        ctx.request_repaint_after(std::time::Duration::from_millis(1560));
    }

    // 删除
    let del_id = Id::unique(("tbl_bar_del", params.idx));
    let (del_hover, del_click) =
        interact_btn(ui, del_rect, del_id, true, "删除（可在设置中重新插入）");
    if del_hover {
        p.rect_filled(del_rect, 8.0, pal.danger_soft);
        p.rect_stroke(
            del_rect,
            8.0,
            Stroke::new(1.0, pal.alpha(pal.danger, 0.25)),
            StrokeKind::Inside,
        );
    }
    let del_color = if del_hover { pal.danger } else { pal.ink_soft };
    paint_trash_icon(
        &p,
        Rect::from_center_size(
            Pos2::new(right_icon_center_x(del_rect), cy),
            Vec2::splat(RIGHT_ICON_SIZE),
        ),
        del_color,
    );
    let g = p.layout_no_wrap("删除".to_owned(), copy_font.clone(), del_color);
    p.galley(
        Pos2::new(right_content_x(del_rect), cy - g.size().y / 2.0),
        g,
        del_color,
    );
    if del_click {
        out.delete = true;
    }

    // 齿轮
    let pop_idx: Option<usize> = ctx.data(|d| d.get_temp::<usize>(pop_key));
    let mut pop_open = pop_idx == Some(params.idx);
    let gear_id = Id::unique(("tbl_bar_gear", params.idx));
    let gear_resp = ui.interact(gear_rect, gear_id, Sense::click());
    let gear_hover = gear_resp.hovered();
    let gear_click = gear_resp.clicked();
    if gear_hover {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    let gear_hover_amt = ctx.animate_bool_with_time(
        Id::unique(("tbl_bar_gear_hover", params.idx)),
        gear_hover || pop_open,
        0.2,
    );
    if pop_open {
        p.rect_filled(gear_rect, 8.0, pal.primary_soft);
        p.rect_stroke(
            gear_rect.expand(1.5),
            9.5,
            Stroke::new(3.0, pal.alpha(pal.primary, 0.16)),
            StrokeKind::Outside,
        );
    } else if gear_hover {
        p.rect_filled(gear_rect, 8.0, pal.hover);
    }
    let gear_color = if pop_open {
        pal.primary
    } else if gear_hover {
        pal.primary
    } else {
        pal.ink_soft
    };
    paint_gear_icon(
        &p,
        Rect::from_center_size(gear_rect.center(), Vec2::splat(14.0)),
        gear_color,
        gear_hover_amt * 0.2 * std::f32::consts::TAU / 2.0,
    );
    if gear_click {
        pop_open = !pop_open;
        if pop_open {
            ctx.data_mut(|d| d.insert_temp(pop_key, params.idx));
        } else {
            ctx.data_mut(|d| d.remove::<usize>(pop_key));
        }
    }

    if pop_open {
        table_settings_pop(&ctx, &pal, params.idx, gear_rect, &mut out);
    }

    out
}

fn job_wrapped(text: &str, font: FontId, color: Color32, max_w: f32, lh: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w;
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            line_height: Some(lh),
            ..Default::default()
        },
    );
    job
}

fn paint_switch(ui: &mut Ui, rect: Rect, id: Id, on: bool, pal: &TablePalette) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let t = ui.ctx().animate_bool_with_time(id.with("anim"), on, 0.2);
    let p = ui.painter();
    let bg = if on {
        mix(pal.primary, pal.primary2, 0.35)
    } else {
        pal.pill
    };
    p.rect_filled(rect, 10.0, bg);
    p.rect_stroke(
        rect,
        10.0,
        Stroke::new(
            1.0,
            if on {
                Color32::TRANSPARENT
            } else {
                pal.pill_line
            },
        ),
        StrokeKind::Inside,
    );
    let knob_x = rect.left() + 2.0 + (rect.width() - 16.0) * t + 7.0;
    let knob = Pos2::new(knob_x, rect.center().y);
    p.circle_filled(knob, 7.0, if on { Color32::WHITE } else { pal.muted });
    resp.clicked()
}

fn table_settings_pop(
    ctx: &egui::Context,
    pal: &TablePalette,
    idx: usize,
    gear_rect: Rect,
    out: &mut TableBarOut,
) {
    let screen = ctx.content_rect();
    let down = gear_rect.bottom() + 600.0 < screen.bottom();
    let pos = if down {
        Pos2::new(gear_rect.right(), gear_rect.bottom() + 10.0)
    } else {
        Pos2::new(gear_rect.right(), gear_rect.top() - 10.0)
    };
    let pivot = if down {
        egui::Align2::RIGHT_TOP
    } else {
        egui::Align2::RIGHT_BOTTOM
    };
    let pop_id = Id::unique("markd_table_settings_pop");
    let frame = egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.line_strong))
        .corner_radius(16.0)
        .inner_margin(Margin {
            left: 13,
            right: 13,
            top: 13,
            bottom: 9,
        });
    let area_resp = egui::Area::new(pop_id)
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .pivot(pivot)
        .constrain_to(screen)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(274.0);
                // 头部
                let (head_rect, _) = ui.allocate_exact_size(Vec2::new(274.0, 30.0), Sense::hover());
                let hp = ui.painter().clone();
                let icon_rect = Rect::from_min_size(head_rect.min, Vec2::splat(30.0));
                hp.rect_filled(icon_rect, 9.0, pal.primary_soft);
                paint_table_icon(
                    &hp,
                    Rect::from_center_size(icon_rect.center(), Vec2::splat(16.0)),
                    pal.primary,
                );
                paint_text(
                    &hp,
                    Pos2::new(head_rect.left() + 39.0, head_rect.top() - 1.0),
                    "表格快捷工具条",
                    bold(12.5),
                    pal.ink,
                );
                paint_text(
                    &hp,
                    Pos2::new(head_rect.left() + 39.0, head_rect.top() + 15.0),
                    "显示在表格上方的操作条",
                    regular(10.5),
                    pal.muted,
                );
                let sw_rect = Rect::from_min_size(
                    Pos2::new(head_rect.right() - 34.0, head_rect.center().y - 10.0),
                    Vec2::new(34.0, 20.0),
                );
                let toggled =
                    paint_switch(ui, sw_rect, Id::unique(("tbl_pop_switch", idx)), true, pal);
                if toggled {
                    out.set_show = Some(false);
                    ctx.data_mut(|d| d.remove::<usize>(pop_key()));
                }

                ui.add_space(11.0);
                // 说明
                let desc_job = job_wrapped(
                    "包含 +行 / −行 / +列 / −列、对齐、复制与删除表格等快捷操作。",
                    regular(11.5),
                    pal.ink_soft,
                    274.0,
                    19.0,
                );
                let desc_g = ui.painter().layout_job(desc_job);
                let (desc_rect, _) =
                    ui.allocate_exact_size(Vec2::new(274.0, desc_g.size().y), Sense::hover());
                ui.painter().galley(desc_rect.min, desc_g, pal.ink_soft);
                ui.add_space(10.0);

                // 提示框
                let note_job = job_wrapped(
                    "关闭后工具条会立即隐藏，可在「设置 → 编辑」里重新开启。",
                    regular(10.5),
                    pal.muted,
                    274.0 - 18.0 - 12.0 - 6.0,
                    16.5,
                );
                let note_g = ui.painter().layout_job(note_job);
                let note_h = (note_g.size().y.max(13.0) + 16.0).max(32.0);
                let (note_rect, _) =
                    ui.allocate_exact_size(Vec2::new(274.0, note_h), Sense::hover());
                let np = ui.painter().clone();
                np.rect_filled(note_rect, 9.0, pal.pill);
                np.rect_stroke(
                    note_rect,
                    9.0,
                    Stroke::new(1.0, pal.pill_line),
                    StrokeKind::Inside,
                );
                paint_info_icon(
                    &np,
                    Rect::from_center_size(
                        Pos2::new(note_rect.left() + 9.0 + 6.0, note_rect.center().y),
                        Vec2::splat(12.0),
                    ),
                    pal.muted,
                );
                np.galley(
                    Pos2::new(
                        note_rect.left() + 9.0 + 12.0 + 6.0,
                        note_rect.center().y - note_g.size().y / 2.0,
                    ),
                    note_g,
                    pal.muted,
                );
                ui.add_space(8.0);

                // ---------- 折叠时保留预览卡片（与代码块设置浮层同结构） ----------
                let display_cfg = table_display(ctx);
                let fold_n = display_cfg.partial_rows.clamp(1, 50);
                let fold_preview = display_cfg.partial_display;
                let (fold_card, _) =
                    ui.allocate_exact_size(Vec2::new(274.0, 92.0), Sense::hover());
                let fp = ui.painter().clone();
                fp.rect_filled(fold_card, 11.0, pal.pill);
                fp.rect_stroke(
                    fold_card,
                    11.0,
                    Stroke::new(1.0, pal.pill_line),
                    StrokeKind::Inside,
                );
                paint_text(
                    &fp,
                    Pos2::new(fold_card.left() + 10.0, fold_card.top() + 10.0),
                    "折叠时保留预览",
                    bold(11.5),
                    pal.ink,
                );
                let fold_sw_rect = Rect::from_min_size(
                    Pos2::new(fold_card.right() - 10.0 - 36.0, fold_card.top() + 7.0),
                    Vec2::new(36.0, 21.0),
                );
                if paint_switch(
                    ui,
                    fold_sw_rect,
                    Id::unique(("tbl_pop_fold_switch", idx)),
                    fold_preview,
                    &pal,
                ) {
                    out.set_fold_preview = Some(!fold_preview);
                }
                let fold_hint = if fold_preview {
                    format!("超过 {fold_n} 行时，仅保留前 {fold_n} 行")
                } else {
                    "关闭后折叠会收起全部表格".to_string()
                };
                paint_text(
                    &fp,
                    Pos2::new(fold_card.left() + 10.0, fold_card.top() + 32.0),
                    &fold_hint,
                    regular(10.0),
                    pal.muted,
                );
                let dim_t = if fold_preview { 1.0 } else { 0.42 };
                let ctrl_top = fold_card.top() + 55.0;
                let step_x = fold_card.left() + 10.0;
                let minus_r = Rect::from_min_size(Pos2::new(step_x, ctrl_top), Vec2::new(24.0, 26.0));
                let val_r = Rect::from_min_size(Pos2::new(step_x + 24.0, ctrl_top), Vec2::new(28.0, 26.0));
                let plus_r = Rect::from_min_size(Pos2::new(step_x + 52.0, ctrl_top), Vec2::new(24.0, 26.0));
                for (r, sym) in [(minus_r, "-"), (plus_r, "+")] {
                    let resp = ui.interact(
                        r,
                        Id::unique(("tbl_pop_fold_step", idx, sym)),
                        Sense::click(),
                    );
                    if resp.hovered() && fold_preview {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let ht = if fold_preview {
                        ctx.animate_bool_with_time(
                            Id::unique(("tbl_pop_fold_step_h", idx, sym)),
                            resp.hovered(),
                            0.12,
                        )
                    } else {
                        0.0
                    };
                    fp.rect_filled(r, 7.0, mix(pal.card, pal.hover, ht));
                    fp.rect_stroke(
                        r,
                        7.0,
                        Stroke::new(1.0, mix(pal.line_strong, pal.primary, 0.4 * ht)),
                        StrokeKind::Inside,
                    );
                    let sym_col = pal.ink_soft.gamma_multiply(dim_t);
                    let sg = fp.layout_no_wrap(sym.to_owned(), bold(13.0), sym_col);
                    fp.galley(
                        Pos2::new(
                            r.center().x - sg.size().x / 2.0,
                            r.center().y - sg.size().y / 2.0,
                        ),
                        sg,
                        sym_col,
                    );
                    if fold_preview && resp.clicked() {
                        let next = if sym == "-" {
                            fold_n.saturating_sub(1).max(1)
                        } else {
                            (fold_n + 1).min(50)
                        };
                        out.set_fold_rows = Some(next);
                    }
                }
                fp.rect_filled(val_r.shrink2(Vec2::new(1.0, 0.0)), 0.0, pal.card);
                let val_col = pal.ink.gamma_multiply(dim_t);
                let vg = fp.layout_no_wrap(fold_n.to_string(), bold(11.0), val_col);
                fp.galley(
                    Pos2::new(
                        val_r.center().x - vg.size().x / 2.0,
                        val_r.center().y - vg.size().y / 2.0,
                    ),
                    vg,
                    val_col,
                );
                for (ci, val) in [5usize, 10, 15, 20].iter().enumerate() {
                    let cr = Rect::from_min_size(
                        Pos2::new(step_x + 84.0 + ci as f32 * 40.0, ctrl_top + 1.0),
                        Vec2::new(36.0, 24.0),
                    );
                    let resp = ui.interact(
                        cr,
                        Id::unique(("tbl_pop_fold_chip", idx, ci)),
                        Sense::click(),
                    );
                    if resp.hovered() && fold_preview {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let ht = if fold_preview {
                        ctx.animate_bool_with_time(
                            Id::unique(("tbl_pop_fold_chip_h", idx, ci)),
                            resp.hovered(),
                            0.12,
                        )
                    } else {
                        0.0
                    };
                    let active = fold_n == *val;
                    let fill = if active {
                        pal.primary_soft
                    } else {
                        mix(pal.card, pal.hover, ht)
                    };
                    fp.rect_filled(cr, 7.0, fill);
                    let border = if active {
                        pal.alpha(pal.primary, 0.42)
                    } else {
                        mix(pal.pill_line, pal.primary, 0.28 * ht)
                    };
                    fp.rect_stroke(cr, 7.0, Stroke::new(1.0, border), StrokeKind::Inside);
                    let chip_col = if active {
                        pal.primary
                    } else {
                        pal.ink_soft.gamma_multiply(dim_t)
                    };
                    let cg = fp.layout_no_wrap(val.to_string(), bold(10.5), chip_col);
                    fp.galley(
                        Pos2::new(
                            cr.center().x - cg.size().x / 2.0,
                            cr.center().y - cg.size().y / 2.0,
                        ),
                        cg,
                        chip_col,
                    );
                    if fold_preview && resp.clicked() {
                        out.set_fold_rows = Some(*val);
                    }
                }
                ui.add_space(8.0);

                // ---------- 折叠全部表格 / 展开全部表格 ----------
                let (act_row, _) = ui.allocate_exact_size(Vec2::new(274.0, 31.0), Sense::hover());
                let act_gap = 6.0;
                let act_bw = (274.0 - act_gap) * 0.5;
                for (i, (label, fold)) in
                    [("折叠全部表格", true), ("展开全部表格", false)].iter().enumerate()
                {
                    let br = Rect::from_min_size(
                        Pos2::new(act_row.left() + i as f32 * (act_bw + act_gap), act_row.top()),
                        Vec2::new(act_bw, 31.0),
                    );
                    let id = Id::unique(("tbl_pop_fold_all", idx, i));
                    let (hov, click) = interact_btn(
                        ui,
                        br,
                        id,
                        true,
                        if *fold {
                            "折叠文档里的全部表格"
                        } else {
                            "展开文档里的全部表格"
                        },
                    );
                    let ap = ui.painter();
                    ap.rect_filled(
                        br,
                        9.0,
                        if hov { pal.primary_soft } else { pal.pill },
                    );
                    ap.rect_stroke(
                        br,
                        9.0,
                        Stroke::new(
                            1.0,
                            if hov {
                                pal.alpha(pal.primary, 0.42)
                            } else {
                                pal.pill_line
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    let fg = if hov { pal.primary } else { pal.ink_soft };
                    let g = ap.layout_no_wrap((*label).to_owned(), bold(11.0), fg);
                    ap.galley(
                        Pos2::new(
                            br.center().x - g.size().x / 2.0,
                            br.center().y - g.size().y / 2.0,
                        ),
                        g,
                        fg,
                    );
                    if click {
                        out.fold_all_tables = Some(*fold);
                        ctx.data_mut(|d| d.remove::<usize>(pop_key()));
                    }
                }
                ui.add_space(8.0);

                // ---------- 表格转图片（与代码块设置浮层「代码转图片」同结构） ----------
                const TBL_EXPORT_CARD_H: f32 = 54.0;
                let (ex_card, _) = ui.allocate_exact_size(
                    Vec2::new(274.0, TBL_EXPORT_CARD_H),
                    Sense::hover(),
                );
                let ex_id = Id::unique(("tbl_pop_export_img", idx));
                let ex_resp = ui.interact(ex_card, ex_id, Sense::click());
                if ex_resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let ex_ht = ctx.animate_bool_with_time(
                    Id::unique(("tbl_pop_export_img_h", idx)),
                    ex_resp.hovered(),
                    0.16,
                );
                let exp = ui.painter().clone();
                exp.rect_filled(
                    ex_card,
                    11.0,
                    mix(pal.pill, pal.primary_soft, 0.6 * ex_ht),
                );
                exp.rect_stroke(
                    ex_card,
                    11.0,
                    Stroke::new(
                        1.0,
                        mix(pal.pill_line, pal.primary, 0.36 * ex_ht),
                    ),
                    StrokeKind::Inside,
                );
                let ex_ic = Rect::from_min_size(
                    Pos2::new(ex_card.left() + 10.0, ex_card.top() + (TBL_EXPORT_CARD_H - 28.0) * 0.5),
                    Vec2::splat(28.0),
                );
                exp.rect_filled(ex_ic, 8.0, pal.primary_soft);
                paint_image_icon(
                    &exp,
                    Rect::from_center_size(ex_ic.center(), Vec2::splat(14.0)),
                    pal.primary,
                );
                paint_text(
                    &exp,
                    Pos2::new(ex_card.left() + 46.0, ex_card.top() + 9.0),
                    "表格转图片",
                    bold(11.5),
                    pal.ink,
                );
                paint_text(
                    &exp,
                    Pos2::new(ex_card.left() + 46.0, ex_card.top() + 27.5),
                    "生成可分享的 PNG 图片",
                    regular(10.0),
                    pal.muted,
                );
                const TBL_EX_BTN_W: f32 = 80.0;
                const TBL_EX_BTN_H: f32 = 28.0;
                let ex_btn = Rect::from_min_size(
                    Pos2::new(
                        ex_card.right() - 10.0 - TBL_EX_BTN_W,
                        ex_card.top() + (TBL_EXPORT_CARD_H - TBL_EX_BTN_H) * 0.5,
                    ),
                    Vec2::new(TBL_EX_BTN_W, TBL_EX_BTN_H),
                );
                exp.rect_filled(
                    ex_btn,
                    8.0,
                    mix(pal.primary, pal.primary2, ex_ht * 0.55),
                );
                let ex_font = bold(10.6);
                let ex_label = "导出图片";
                let ex_label_w = exp
                    .layout_no_wrap(ex_label.to_owned(), ex_font.clone(), Color32::WHITE)
                    .size()
                    .x;
                let ex_total = 13.0 + 5.0 + ex_label_w;
                let ex_sx = ex_btn.center().x - ex_total * 0.5;
                paint_image_icon(
                    &exp,
                    Rect::from_center_size(
                        Pos2::new(ex_sx + 6.5, ex_btn.center().y),
                        Vec2::splat(12.5),
                    ),
                    Color32::WHITE,
                );
                paint_text(
                    &exp,
                    Pos2::new(ex_sx + 18.0, ex_btn.center().y - ex_font.size * 0.62),
                    ex_label,
                    ex_font,
                    Color32::WHITE,
                );
                if ex_resp.clicked() {
                    out.export_image = true;
                    ctx.data_mut(|d| d.remove::<usize>(pop_key()));
                }
                ui.add_space(8.0);

                // 数据互通：一键导出 / 导入 CSV（放在最右侧齿轮设置里）。
                let (csv_head, _) = ui.allocate_exact_size(Vec2::new(274.0, 18.0), Sense::hover());
                paint_text(
                    ui.painter(),
                    Pos2::new(csv_head.left(), csv_head.top() + 1.0),
                    "数据互通",
                    bold(11.0),
                    pal.ink_soft,
                );
                ui.add_space(5.0);
                let (csv_row, _) = ui.allocate_exact_size(Vec2::new(274.0, 32.0), Sense::hover());
                let gap = 8.0;
                let btn_w = (274.0 - gap) * 0.5;
                let export_rect = Rect::from_min_size(csv_row.min, Vec2::new(btn_w, 32.0));
                let import_rect = Rect::from_min_size(
                    Pos2::new(csv_row.left() + btn_w + gap, csv_row.top()),
                    Vec2::new(btn_w, 32.0),
                );
                for (rect, label, id_salt, is_export) in [
                    (export_rect, "导出 CSV", "tbl_pop_csv_export", true),
                    (import_rect, "导入 CSV", "tbl_pop_csv_import", false),
                ] {
                    let id = Id::unique((id_salt, idx));
                    let (hov, click) = interact_btn(
                        ui,
                        rect,
                        id,
                        true,
                        if is_export {
                            "把当前表格导出为 CSV 文件"
                        } else {
                            "从本地 CSV 文件导入并替换当前表格"
                        },
                    );
                    let cp = ui.painter();
                    cp.rect_filled(rect, 9.0, if hov { pal.primary_soft } else { pal.pill });
                    cp.rect_stroke(
                        rect,
                        9.0,
                        Stroke::new(
                            1.0,
                            if hov {
                                pal.alpha(pal.primary, 0.45)
                            } else {
                                pal.pill_line
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    let fg = if hov { pal.primary } else { pal.ink_soft };
                    let g = cp.layout_no_wrap(label.to_owned(), bold(11.5), fg);
                    cp.galley(
                        Pos2::new(
                            rect.center().x - g.size().x / 2.0,
                            rect.center().y - g.size().y / 2.0,
                        ),
                        g,
                        fg,
                    );
                    if click {
                        if is_export {
                            out.export_csv = true;
                        } else {
                            out.import_csv = true;
                        }
                        ctx.data_mut(|d| d.remove::<usize>(pop_key()));
                    }
                }
                ui.add_space(8.0);

                // 底部分隔线与「在设置中管理」
                let (foot_rect, _) = ui.allocate_exact_size(Vec2::new(274.0, 33.0), Sense::hover());
                let fp = ui.painter().clone();
                fp.line_segment(
                    [
                        Pos2::new(foot_rect.left(), foot_rect.top() + 0.5),
                        Pos2::new(foot_rect.right(), foot_rect.top() + 0.5),
                    ],
                    Stroke::new(1.0, pal.line),
                );
                let link_w = 7.0 + text_size(ui, "在设置中管理", &bold(11.0)) + 4.0 + 10.0 + 7.0;
                let link_rect = Rect::from_min_size(
                    Pos2::new(foot_rect.right() - link_w, foot_rect.top() + 7.0),
                    Vec2::new(link_w, 26.0),
                );
                let link_id = Id::unique(("tbl_pop_manage", idx));
                let (lhov, lclick) = interact_btn(
                    ui,
                    link_rect,
                    link_id,
                    true,
                    "打开设置的编辑页定位到表格开关",
                );
                if lhov {
                    fp.rect_filled(link_rect, 8.0, pal.hover);
                }
                let lc = pal.primary;
                let g = fp.layout_no_wrap("在设置中管理".to_owned(), bold(11.0), lc);
                fp.galley(
                    Pos2::new(
                        link_rect.left() + 7.0,
                        link_rect.center().y - g.size().y / 2.0,
                    ),
                    g.clone(),
                    lc,
                );
                paint_arrow_right(
                    &fp,
                    Rect::from_center_size(
                        Pos2::new(
                            link_rect.left() + 7.0 + g.size().x + 4.0 + 5.0,
                            link_rect.center().y,
                        ),
                        Vec2::new(10.0, 10.0),
                    ),
                    lc,
                );
                if lclick {
                    out.open_settings = true;
                    ctx.data_mut(|d| d.remove::<usize>(pop_key()));
                }
            });
        });

    // 点击浮层外部关闭
    let pop_rect = area_resp.response.rect;
    let clicked_outside = ctx.input(|i| {
        i.pointer.primary_clicked()
            && i.pointer
                .interact_pos()
                .is_some_and(|pos| !pop_rect.contains(pos) && !gear_rect.contains(pos))
    });
    if clicked_outside {
        ctx.data_mut(|d| d.remove::<usize>(pop_key()));
    }
}

/// 把表格（含表头）转成制表符分隔的纯文本复制内容。
///
/// 单元格里的制表符、换行会破坏 TSV 的行列结构，统一折成空格；普通连续空格
/// 不再压缩（旧实现用 `split_whitespace` 会把 `a  b` 压成 `a b`，粘回 Excel 时
/// 丢内容）。调用方负责先把 Markdown 行内标记转成可见纯文本。
pub fn table_tsv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    cell.replace('\t', " ")
                        .replace('\r', " ")
                        .replace('\n', " ")
                        .trim()
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_column_widths_follow_content() {
        egui::__run_test_ui(|ui| {
            let theme = Theme::get(ThemeKind::Light);
            let rows = vec![
                vec!["A".to_string(), "很长的内容说明标题列".to_string()],
                vec!["1".to_string(), "x".to_string()],
            ];
            let smart = table_column_widths(ui, &theme, 2, 800.0, true, &rows);
            assert!(smart[1] > smart[0] + 80.0, "长内容列应明显更宽: {smart:?}");
            let sum: f32 = smart.iter().sum();
            assert!((sum - 800.0).abs() < 1.0, "列宽总和应铺满可用宽度: {sum}");
            let equal = table_column_widths(ui, &theme, 2, 800.0, false, &rows);
            assert!((equal[0] - equal[1]).abs() < 0.01, "关闭智能列宽后应等宽");
        });
    }

    #[test]
    fn weighted_column_widths_respect_saved_ratio() {
        egui::__run_test_ui(|ui| {
            let theme = Theme::get(ThemeKind::Light);
            let rows = vec![
                vec!["A".to_string(), "B".to_string()],
                vec!["1".to_string(), "2".to_string()],
            ];
            let weights = [6.0f32, 3.0];
            let widths =
                table_column_widths_weighted(ui, &theme, 2, 900.0, true, &rows, Some(&weights));
            assert!(
                (widths[0] - 600.0).abs() < 1.0,
                "第一列应占 2/3：{widths:?}"
            );
            assert!(
                (widths[1] - 300.0).abs() < 1.0,
                "第二列应占 1/3：{widths:?}"
            );
            assert!(
                (widths.iter().sum::<f32>() - 900.0).abs() < 0.5,
                "总宽应铺满：{widths:?}"
            );
            // 权重长度和列数对不上（例如刚插/删列）时回退智能列宽，不 panic。
            let stale = table_column_widths_weighted(
                ui,
                &theme,
                2,
                900.0,
                true,
                &rows,
                Some(&[6.0, 3.0, 2.0]),
            );
            assert_eq!(stale.len(), 2);
            assert!((stale.iter().sum::<f32>() - 900.0).abs() < 0.5);
        });
    }

    #[test]
    fn dragging_a_separator_keeps_adjacent_sum_and_min_width() {
        let start = [300.0f32, 500.0];
        let right = resize_adjacent_columns(&start, 0, 120.0);
        assert_eq!(right.len(), 2);
        assert!((right[0] - 420.0).abs() < 0.01);
        assert!((right[1] - 380.0).abs() < 0.01);
        // 拖过头时被最小列宽钳住：相邻两列总和保持不变。
        let far = resize_adjacent_columns(&start, 0, 2000.0);
        assert!(far[1] >= TABLE_MIN_COL_WIDTH - 0.01);
        assert!((far[0] + far[1] - 800.0).abs() < 0.01);
        let far_left = resize_adjacent_columns(&start, 0, -2000.0);
        assert!(far_left[0] >= TABLE_MIN_COL_WIDTH - 0.01);
        assert!((far_left[0] + far_left[1] - 800.0).abs() < 0.01);
    }

    #[test]
    fn table_fold_visibility_matches_code_block_fold_semantics() {
        let cfg = TableDisplayConfig::default();
        // 默认展开：显示全部数据行。
        assert_eq!(table_visible_data_rows_for(false, &cfg, 35), 35);
        // 折叠且开启预览：只保留前 N 行（默认 10 行）。
        assert_eq!(table_visible_data_rows_for(true, &cfg, 35), 10);
        assert!(table_fold_is_partial(true, &cfg, 35));
        // 折叠但行数不超过阈值：整体收起，只留表头和摘要栏。
        assert_eq!(table_visible_data_rows_for(true, &cfg, 8), 0);
        assert!(!table_fold_is_partial(true, &cfg, 8));
        // 关闭预览：折叠后收起全部数据行。
        let mut cfg_off = cfg;
        cfg_off.partial_display = false;
        assert_eq!(table_visible_data_rows_for(true, &cfg_off, 35), 0);
        // 未折叠时预览开关不影响显示全部行。
        assert_eq!(table_visible_data_rows_for(false, &cfg_off, 35), 35);
    }

    #[test]
    fn edge_plus_buttons_report_row_and_col_inserts() {
        let theme = Theme::get(ThemeKind::Light);
        let row_rects = vec![
            vec![
                Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(100.0, 30.0)),
                Rect::from_min_size(Pos2::new(200.0, 100.0), Vec2::new(100.0, 30.0)),
            ],
            vec![
                Rect::from_min_size(Pos2::new(100.0, 130.0), Vec2::new(100.0, 30.0)),
                Rect::from_min_size(Pos2::new(200.0, 130.0), Vec2::new(100.0, 30.0)),
            ],
        ];
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0));
        let run = |events: Vec<egui::Event>| -> Option<TableOp> {
            let mut clicked = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let pal = table_palette(&theme);
                        clicked = table_edge_plus_menu(ui, &theme, &pal, 9, &row_rects, None);
                    });
                },
            );
            out.textures_delta.clear();
            clicked
        };
        let mv = |p: Pos2| vec![egui::Event::PointerMoved(p)];
        let btn = |p: Pos2, pressed: bool| {
            vec![egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        // 悬停第二行 → 行左侧加号出现，点击它应要求在该行下方插入行。
        run(Vec::new());
        run(mv(Pos2::new(150.0, 145.0)));
        let row_plus = Pos2::new(81.0, 145.0);
        run(mv(row_plus));
        run(btn(row_plus, true));
        let clicked = run(btn(row_plus, false));
        assert!(
            matches!(clicked, Some(TableOp::InsertRow(1))),
            "点击行加号应在第 1 行下方插一行，实际 {clicked:?}"
        );

        // 悬停表头第二列 → 列顶部加号出现，点击它应要求在该列右侧插入列。
        run(Vec::new());
        run(mv(Pos2::new(250.0, 110.0)));
        let col_plus = Pos2::new(250.0, 100.0);
        run(mv(col_plus));
        run(btn(col_plus, true));
        let clicked = run(btn(col_plus, false));
        assert!(
            matches!(clicked, Some(TableOp::InsertCol(1))),
            "点击列加号应在第 1 列右侧插一列，实际 {clicked:?}"
        );
    }

    /// 表格工具条的对齐控件只画图标（四条实心横杠），不再画「左对齐 / 居中 / 右对齐」文字。
    #[test]
    fn align_buttons_are_icons_only_with_solid_bars() {
        let theme = Theme::get(ThemeKind::Light);
        let pal = TablePalette::new(false);
        let aligns = [Align::Left, Align::Left, Align::Left];
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 200.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let _ = table_bar(
                        ui,
                        &theme,
                        TableBarParams {
                            idx: 0,
                            rows: 3,
                            cols: 3,
                            active: Some((1, 1)),
                            whole_table_selected: false,
                            aligns: &aligns,
                            show_bar: true,
                            has_caption: false,
                            caption: "",
                            folded: false,
                        },
                    );
                });
            },
        );
        out.textures_delta.clear();
        let mut flat: Vec<&egui::Shape> = Vec::new();
        for cs in &out.shapes {
            flatten_shape(&cs.shape, &mut flat);
        }
        for s in &flat {
            if let egui::Shape::Text(t) = s {
                let text = t.galley.text();
                assert!(
                    !matches!(text, "左对齐" | "居中" | "右对齐"),
                    "对齐控件不应再绘制文字：{text}"
                );
            }
        }
        let bars = flat
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    egui::Shape::Rect(r)
                        if r.rect.height() == 2.0 && r.fill == pal.primary
                )
            })
            .count();
        assert_eq!(bars, 4, "选中的左对齐应画 4 条实心横杠，实际 {bars}");
    }

    /// 整张表被拖选后，即使活动单元格仍在第一列，点「居中」也必须给整表
    /// 发 `SetAlign(Center)`；只有零散单元格选区才沿用「当前列」语义。
    #[test]
    fn whole_table_selection_sets_alignment_for_whole_table() {
        let theme = Theme::get(ThemeKind::Light);
        let aligns = [Align::Left, Align::Left, Align::Left];
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 200.0));
        let click_center = |whole: bool| -> Option<TableOp> {
            let ctx = egui::Context::default();
            let mut last_op = None;
            let mut run = |events: Vec<egui::Event>| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |root| {
                        egui::CentralPanel::default().show(root, |ui| {
                            let bar = table_bar(
                                ui,
                                &theme,
                                TableBarParams {
                                    idx: 0,
                                    rows: 3,
                                    cols: 3,
                                    active: Some((0, 0)),
                                    whole_table_selected: whole,
                                    aligns: &aligns,
                                    show_bar: true,
                                    has_caption: false,
                                    caption: "",
                                    folded: false,
                                },
                            );
                            if bar.op.is_some() {
                                last_op = bar.op;
                            }
                        });
                    },
                );
                out.textures_delta.clear();
                out
            };
            // 先量出对齐分段控件（第三个 100×30、圆角 10 的盒子），点中间按钮。
            let probe = run(Vec::new());
            let mut flat: Vec<&egui::Shape> = Vec::new();
            for cs in &probe.shapes {
                flatten_shape(&cs.shape, &mut flat);
            }
            let mut boxes: Vec<Rect> = flat
                .iter()
                .filter_map(|s| match s {
                    egui::Shape::Rect(r)
                        if (r.rect.width() - 100.0).abs() < 0.5
                            && (r.rect.height() - 30.0).abs() < 0.5
                            && r.corner_radius.nw == 10 =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect();
            boxes.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
            let seg = *boxes.last().expect("应画出对齐分段控件");
            let pos = Pos2::new(seg.center().x, seg.center().y);
            run(vec![egui::Event::PointerMoved(pos)]);
            run(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            run(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            last_op
        };
        assert!(
            matches!(click_center(true), Some(TableOp::SetAlign(Align::Center))),
            "整表选中时点居中应对整表生效"
        );
        assert!(
            matches!(
                click_center(false),
                Some(TableOp::SetAlignCol(0, Align::Center))
            ),
            "未拖满整表时应保持当前列对齐语义"
        );
    }

    /// 右侧四个按钮（标题 / 复制 / 删除 / 齿轮）的可见内容间距必须一致：
    /// 以前复制按钮按「已复制」的较宽文案预留宽度，把复制到删除的间距撑大了 12px。
    #[test]
    fn right_bar_buttons_have_even_visual_spacing() {
        let theme = Theme::get(ThemeKind::Light);
        let aligns = [Align::Left, Align::Left, Align::Left];
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 200.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let _ = table_bar(
                        ui,
                        &theme,
                        TableBarParams {
                            idx: 0,
                            rows: 3,
                            cols: 3,
                            active: Some((1, 1)),
                            whole_table_selected: false,
                            aligns: &aligns,
                            show_bar: true,
                            has_caption: false,
                            caption: "",
                            folded: false,
                        },
                    );
                });
            },
        );
        out.textures_delta.clear();
        let mut flat: Vec<egui::Shape> = Vec::new();
        fn walk(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
            match shape {
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                other => out.push(other.clone()),
            }
        }
        for cs in &out.shapes {
            walk(&cs.shape, &mut flat);
        }
        let text_rect = |label: &str| -> Rect {
            flat.iter()
                .find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("缺少按钮文字：{label}"))
        };
        let fold_text = text_rect("折叠");
        let cap_text = text_rect("标题");
        let copy_text = text_rect("复制");
        let del_text = text_rect("删除");
        let cy = fold_text.center().y;
        // 取指定横向窗口内、按钮行高度范围内的非文字图形，返回其最左可见坐标。
        let icon_left = |x0: f32, x1: f32| -> f32 {
            flat.iter()
                .filter(|s| !matches!(s, egui::Shape::Text(_)))
                .map(|s| s.visual_bounding_rect())
                .filter(|r| {
                    r.width() < 40.0
                        && r.height() < 40.0
                        && r.center().x >= x0
                        && r.center().x <= x1
                        && (r.center().y - cy).abs() < 12.0
                })
                .map(|r| r.min.x)
                .fold(f32::INFINITY, f32::min)
        };
        let cap_icon_x = icon_left(fold_text.max.x, cap_text.min.x);
        let copy_icon_x = icon_left(cap_text.max.x, copy_text.min.x);
        let del_icon_x = icon_left(copy_text.max.x, del_text.min.x);
        let gear_icon_x = icon_left(del_text.max.x, del_text.max.x + 48.0);
        let g_fold_cap = cap_icon_x - fold_text.max.x;
        let g_cap_copy = copy_icon_x - cap_text.max.x;
        let g_copy_del = del_icon_x - copy_text.max.x;
        let g_del_gear = gear_icon_x - del_text.max.x;
        for (name, g) in [
            ("折叠→标题", g_fold_cap),
            ("标题→复制", g_cap_copy),
            ("复制→删除", g_copy_del),
            ("删除→齿轮", g_del_gear),
        ] {
            assert!(
                (g - g_cap_copy).abs() < 1.5,
                "{name} 可见间距 {g:.1} 应与标题→复制 {g_cap_copy:.1} 一致"
            );
        }
        assert!(
            (16.0..=23.0).contains(&g_cap_copy),
            "右侧按钮可见间距应保持紧凑一致，实际 {g_cap_copy:.1}"
        );
    }

    /// 标题按钮与复制 / 删除使用同一套中性底色：已有标题时不再常驻紫底胶囊，
    /// 悬停时才出现与其他按钮一致的浅色底与描边。
    #[test]
    fn caption_button_uses_neutral_background_and_hover_feedback() {
        let theme = Theme::get(ThemeKind::Light);
        let pal = TablePalette::new(false);
        let aligns = [Align::Left, Align::Left, Align::Left];
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 200.0));
        let show = |events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let _ = table_bar(
                            ui,
                            &theme,
                            TableBarParams {
                                idx: 0,
                                rows: 3,
                                cols: 3,
                                active: Some((1, 1)),
                                whole_table_selected: false,
                                aligns: &aligns,
                                show_bar: true,
                                has_caption: true,
                                caption: "示例标题",
                                folded: false,
                            },
                        );
                    });
                },
            );
            out.textures_delta.clear();
            out
        };
        let flatten = |out: &egui::FullOutput| {
            let mut flat: Vec<egui::Shape> = Vec::new();
            fn walk(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
                match shape {
                    egui::Shape::Vec(v) => {
                        for s in v {
                            walk(s, out);
                        }
                    }
                    other => out.push(other.clone()),
                }
            }
            for cs in &out.shapes {
                walk(&cs.shape, &mut flat);
            }
            flat
        };

        let out = show(Vec::new());
        let flat = flatten(&out);
        let stale_bg = pal.alpha(pal.primary, 0.08);
        assert!(
            !flat.iter().any(|s| matches!(
                s,
                egui::Shape::Rect(r)
                    if r.fill == stale_bg && (r.rect.height() - 28.0).abs() < 0.5
            )),
            "有标题时标题按钮也不应常驻紫色胶囊底"
        );
        let (text_pos, text_size) = flat
            .iter()
            .find_map(|s| match s {
                egui::Shape::Text(t) if t.galley.text() == "标题" => {
                    Some((t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("应绘制标题按钮文字");
        let cap_center = Pos2::new(
            text_pos.x + text_size.x * 0.5,
            text_pos.y + text_size.y * 0.5,
        );

        // 移动指针到标题按钮上，应出现与复制 / 删除相同的 hover 底色。
        let _ = show(vec![egui::Event::PointerMoved(cap_center)]);
        let out = show(vec![egui::Event::PointerMoved(cap_center)]);
        let flat = flatten(&out);
        assert!(
            flat.iter().any(|s| matches!(
                s,
                egui::Shape::Rect(r)
                    if r.fill == pal.hover && r.rect.contains(cap_center)
            )),
            "悬停标题按钮时应出现与其它按钮一致的中性 hover 底色"
        );
    }

    fn flatten_shape<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
        match shape {
            egui::Shape::Vec(v) => {
                for s in v {
                    flatten_shape(s, out);
                }
            }
            other => out.push(other),
        }
    }

    /// 加行/减行、加列/减列各占一个与右侧对齐控件同尺寸（100×30、圆角 10）的盒子。
    #[test]
    fn row_and_col_ops_use_two_boxes_matching_align_control() {
        let theme = Theme::get(ThemeKind::Light);
        let aligns = [Align::Left, Align::Left, Align::Left];
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 200.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let _ = table_bar(
                        ui,
                        &theme,
                        TableBarParams {
                            idx: 0,
                            rows: 3,
                            cols: 3,
                            active: Some((1, 1)),
                            whole_table_selected: false,
                            aligns: &aligns,
                            show_bar: true,
                            has_caption: false,
                            caption: "",
                            folded: false,
                        },
                    );
                });
            },
        );
        out.textures_delta.clear();
        let mut flat: Vec<&egui::Shape> = Vec::new();
        for cs in &out.shapes {
            flatten_shape(&cs.shape, &mut flat);
        }
        let boxes = flat
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    egui::Shape::Rect(r)
                        if (r.rect.width() - 100.0).abs() < 0.5
                            && (r.rect.height() - 30.0).abs() < 0.5
                            && r.corner_radius.nw == 10
                )
            })
            .count();
        assert!(
            boxes >= 3,
            "应有两个操作盒子和一个对齐盒子（同尺寸），实际 {boxes}"
        );
    }

    #[test]
    fn zebra_stripes_only_alternate_data_rows() {
        let pal = table_palette(&Theme::get(ThemeKind::Light));
        let even = table_cell_fill(&pal, true, false, 0, false, false, false);
        let odd = table_cell_fill(&pal, true, false, 1, false, false, false);
        assert_ne!(even, odd, "斑马纹开启时奇偶数据行底色应不同");
        let odd_off = table_cell_fill(&pal, false, false, 1, false, false, false);
        assert_eq!(even, odd_off, "关闭斑马纹后所有数据行同色");
        let head = table_cell_fill(&pal, true, true, 1, false, false, false);
        assert_ne!(head, odd, "表头底色不随斑马纹变化");
    }
}
