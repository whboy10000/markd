//! 表格右上角悬浮操作盒与齿轮设置浮层。
//!
//! 操作盒只在表格处于活动编辑态（点击单元格后）显示，视觉尺寸对齐代码块
//! 右上角操作盒：复制、删除、竖线分隔、折叠与设置齿轮；齿轮打开 `.tbl-pop` 浮层，
//! 行列增删、对齐与标题设置仍收进单元格右键菜单。

use crate::ast::Align;
use crate::theme::{Theme, ThemeKind};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, CursorIcon, FontFamily, FontId, Id, Margin, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
use markd_ui_shared::TableOp;

use crate::config::{TablePalette, copied_key, mix, pop_key, table_display, table_palette};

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

/// 表格折叠按钮图标：与代码块操作盒里的 `Ic::Fold` 完全同形（24 网格的向上折线 + 底线）。
fn paint_fold_chevron_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new((1.9 * s / 24.0).max(1.0), color);
    p.add(Shape::line(
        vec![
            gp(o, s, 7.0, 14.0),
            gp(o, s, 12.0, 9.0),
            gp(o, s, 17.0, 14.0),
        ],
        sw,
    ));
    p.line_segment([gp(o, s, 7.0, 18.0), gp(o, s, 17.0, 18.0)], sw);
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
    /// 当前表格是否处于折叠态（右上角折叠按钮显示「展开」/「折叠」）。
    pub folded: bool,
}

#[derive(Default)]
pub struct TableBarOut {
    pub op: Option<TableOp>,
    pub copy: bool,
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
    /// 齿轮浮层里切换了「多列横向滚动」。
    pub set_hscroll_over_five: Option<bool>,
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
    let last_cell = first_row.last()?;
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
        && r0.bottom() > clip.top() + 1.0
        && r0.top() < clip.bottom() - 1.0
    {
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

    if let Some(ci) = st.col
        && st.col_a > 0.01
        && let Some(cell) = first_row.get(ci)
        && header.bottom() > clip.top() + 1.0
        && header.top() < clip.bottom() + 1.0
    {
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

    let _ = theme;
    clicked
}

/// 表格退出活动编辑态（变成静止渲染态）时收起设置浮层，避免下次进入表格又自动打开。
pub fn dismiss_table_settings_pop(ctx: &egui::Context, idx: usize) {
    let key = pop_key();
    if ctx.data(|d| d.get_temp::<usize>(key)) == Some(idx) {
        ctx.data_mut(|d| d.remove::<usize>(key));
    }
}

/// 表格右上角悬浮操作盒的定位信息。
#[derive(Clone, Copy)]
pub struct TableFloatParams {
    pub idx: usize,
    pub folded: bool,
    /// 表格外框矩形：按钮固定在视口右缘，不随多列横向滚动移动。
    pub table_rect: Rect,
    /// 首行（表头）可视矩形：按钮与表头顶边对齐。
    pub header_rect: Rect,
}

/// 表格右上角的「复制 / 删除 / 折叠 / 设置」悬浮操作盒。
///
/// 视觉尺寸与代码块右上角操作盒一致（高 28、按钮高 24、圆角 10、紧凑图标 +
/// 文字），只在表格进入活动编辑态（点击单元格）后由编辑态调用。
pub fn table_float_bar(ui: &mut Ui, theme: &Theme, params: TableFloatParams) -> TableBarOut {
    let pal = TablePalette::new(theme.kind == ThemeKind::Dark);
    let ctx = ui.ctx().clone();
    let mut out = TableBarOut::default();
    let pop_key = pop_key();

    const BOX_H: f32 = 28.0;
    const BTN_H: f32 = 24.0;
    const ICON: f32 = 12.5;
    const FONT_SIZE: f32 = 10.5;
    const TEXT_GAP: f32 = 4.0;
    const BTN_PAD: f32 = 5.0;
    const BOX_PAD_X: f32 = 3.0;
    const BTN_GAP: f32 = 1.0;
    const SEP_GAP: f32 = 4.0;
    const SET_W: f32 = 26.0;

    let font = bold(FONT_SIZE);
    let btn_w = |label: &str| ICON + TEXT_GAP + text_size(ui, label, &font) + BTN_PAD * 2.0;
    let now = ctx.input(|i| i.time);
    let copied = ctx
        .data(|d| d.get_temp::<f64>(copied_key(params.idx)))
        .is_some_and(|t| now - t < 1.5);
    if copied {
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
    let copy_label = if copied { "已复制" } else { "复制" };
    let fold_label = if params.folded { "展开" } else { "折叠" };
    // 复制按钮按「已复制」预留固定宽度，点击后文字变长不会把整盒按钮挤移位。
    let copy_w = btn_w("已复制");
    let del_w = btn_w("删除");
    let fold_w = btn_w(fold_label);
    // 盒内左右各 3；按钮间隔 1，分隔线占 1 + 两侧各 2（与代码块操作盒同口径）。
    let inner_w =
        copy_w + BTN_GAP + del_w + BTN_GAP + SEP_GAP + 1.0 + fold_w + BTN_GAP + SET_W;
    let box_w = inner_w + BOX_PAD_X * 2.0;
    // 表格外框是 16px 圆角，操作盒再往里缩一点（右 10、上 2–4），避免被圆角遮罩切角。
    let top = params.header_rect.top()
        + ((params.header_rect.height() - BOX_H) * 0.5).clamp(2.0, 4.0);
    let right = params.table_rect.right() - 10.0;
    let left = (right - box_w).max(params.table_rect.left() + 4.0);
    let act_box = Rect::from_min_size(Pos2::new(left, top), Vec2::new(box_w, BOX_H));
    out.bar_rect = Some(act_box);
    ctx.data_mut(|d| d.insert_temp(table_bar_rect_id(), act_box));

    let p = ui.painter().clone();
    let radius = CornerRadius::same(10);
    let shadow_col = if pal.dark {
        Color32::from_rgba_unmultiplied(0, 0, 0, 130)
    } else {
        Color32::from_rgba_unmultiplied(28, 40, 90, 42)
    };
    p.add(
        egui::epaint::Shadow {
            offset: [0, 5],
            blur: 14,
            spread: 0,
            color: shadow_col,
        }
        .as_shape(act_box, 10.0),
    );
    p.rect_filled(act_box, radius, pal.alpha(pal.card, 0.94));
    p.rect_stroke(
        act_box,
        radius,
        Stroke::new(
            1.0,
            mix(pal.line, pal.alpha(pal.primary, 0.24), 0.55),
        ),
        StrokeKind::Inside,
    );
    let hl = if pal.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 148)
    };
    p.line_segment(
        [
            Pos2::new(act_box.left() + 10.0, act_box.top() + 1.0),
            Pos2::new(act_box.right() - 10.0, act_box.top() + 1.0),
        ],
        Stroke::new(1.0, hl),
    );

    let btn_y = act_box.top() + (BOX_H - BTN_H) * 0.5;
    let mut x = act_box.left() + BOX_PAD_X;
    let copy_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(copy_w, BTN_H));
    x = copy_r.right() + BTN_GAP;
    let del_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(del_w, BTN_H));
    x = del_r.right() + BTN_GAP;
    let sep_x = x + SEP_GAP * 0.5;
    x += SEP_GAP + 1.0;
    let fold_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(fold_w, BTN_H));
    x = fold_r.right() + BTN_GAP;
    let set_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(SET_W, BTN_H));

    // 复制
    let copy_id = Id::unique(("tbl_float_copy", params.idx));
    let (copy_click, copy_fg) = float_btn_frame(
        ui,
        &p,
        &pal,
        copy_r,
        copy_id,
        copied,
        false,
        false,
        if copied {
            "已复制"
        } else {
            "复制表格内容（含表头）"
        },
    );
    float_btn_label(
        &p,
        copy_r,
        copy_label,
        &font,
        copy_fg,
        if copied {
            Some(paint_check_icon as fn(&egui::Painter, Rect, Color32))
        } else {
            Some(paint_copy_icon as fn(&egui::Painter, Rect, Color32))
        },
    );
    if copy_click && !copied {
        ctx.data_mut(|d| d.insert_temp(copied_key(params.idx), now));
        out.copy = true;
        ctx.request_repaint_after(std::time::Duration::from_millis(1560));
    }

    // 删除
    let del_id = Id::unique(("tbl_float_del", params.idx));
    let (del_click, del_fg) = float_btn_frame(
        ui,
        &p,
        &pal,
        del_r,
        del_id,
        false,
        true,
        false,
        "删除表格",
    );
    float_btn_label(
        &p,
        del_r,
        "删除",
        &font,
        del_fg,
        Some(paint_trash_icon as fn(&egui::Painter, Rect, Color32)),
    );
    if del_click {
        out.delete = true;
    }

    // 删除与折叠之间的小竖线
    p.line_segment(
        [
            Pos2::new(sep_x, act_box.center().y - 8.0),
            Pos2::new(sep_x, act_box.center().y + 8.0),
        ],
        Stroke::new(1.0, mix(pal.line, pal.ink_soft, 0.4)),
    );

    // 折叠
    let fold_id = Id::unique(("tbl_float_fold", params.idx));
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
    let (fold_click, fold_fg) = float_btn_frame(
        ui, &p, &pal, fold_r, fold_id, false, false, false, &fold_tip,
    );
    float_btn_label(
        &p,
        fold_r,
        fold_label,
        &font,
        fold_fg,
        Some(paint_fold_chevron_icon as fn(&egui::Painter, Rect, Color32)),
    );
    if fold_click {
        out.toggle_fold = true;
    }

    // 齿轮
    let pop_idx: Option<usize> = ctx.data(|d| d.get_temp::<usize>(pop_key));
    let mut pop_open = pop_idx == Some(params.idx);
    let gear_id = Id::unique(("tbl_float_gear", params.idx));
    let gear_resp = ui.interact(set_r, gear_id, Sense::click());
    let gear_hover = gear_resp.hovered();
    if gear_hover {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
        let _ = gear_resp.clone().on_hover_text("表格设置");
    }
    if gear_resp.clicked() {
        pop_open = !pop_open;
        if pop_open {
            ctx.data_mut(|d| d.insert_temp(pop_key, params.idx));
        } else {
            ctx.data_mut(|d| d.remove::<usize>(pop_key));
        }
    }
    let gear_ht = ctx.animate_bool_with_time(
        Id::unique(("tbl_float_gear_hover", params.idx)),
        gear_hover || pop_open,
        0.2,
    );
    if pop_open {
        p.rect_filled(set_r, 8.0, pal.primary_soft);
        p.rect_stroke(
            set_r,
            8.0,
            Stroke::new(1.0, pal.alpha(pal.primary, 0.34)),
            StrokeKind::Inside,
        );
    } else if gear_ht > 0.001 {
        p.rect_filled(set_r, 8.0, pal.alpha(pal.hover, gear_ht));
    }
    let gear_color = if pop_open {
        pal.primary
    } else {
        mix(pal.ink_soft, pal.ink, gear_ht)
    };
    paint_gear_icon(
        &p,
        Rect::from_center_size(set_r.center(), Vec2::splat(ICON)),
        gear_color,
        gear_ht * 0.2 * std::f32::consts::TAU / 2.0,
    );

    if pop_open {
        table_settings_pop(&ctx, &pal, params.idx, set_r, &mut out);
    }

    out
}

/// 悬浮操作盒按钮的底与描边、悬停文字与点击状态；返回 `(clicked, fg)`。
#[allow(clippy::too_many_arguments)]
fn float_btn_frame(
    ui: &mut Ui,
    p: &egui::Painter,
    pal: &TablePalette,
    rect: Rect,
    id: Id,
    success: bool,
    danger: bool,
    active: bool,
    tip: &str,
) -> (bool, Color32) {
    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        let _ = resp.clone().on_hover_text(tip);
    }
    let ht = ui
        .ctx()
        .animate_bool_with_time(id.with("gh"), resp.hovered(), 0.16);
    let down = resp.is_pointer_button_down_on();
    let radius = CornerRadius::same(8);
    let (bg, border, fg) = if success {
        (pal.green_soft, Some(Stroke::new(1.0, pal.green_line)), pal.green)
    } else if active {
        (
            pal.primary_soft,
            Some(Stroke::new(1.0, pal.alpha(pal.primary, 0.34))),
            pal.primary,
        )
    } else if ht > 0.001 || down {
        let amt = if down { ht.max(0.75) } else { ht };
        let bg = if danger {
            pal.alpha(pal.danger, 0.08 * amt)
        } else {
            pal.alpha(pal.hover, amt)
        };
        let border = if danger {
            Stroke::new(1.0, pal.alpha(pal.danger, 0.28 * amt))
        } else {
            Stroke::new(1.0, mix(Color32::TRANSPARENT, pal.line, amt))
        };
        let fg = if danger {
            mix(pal.ink_soft, pal.danger, amt)
        } else {
            mix(pal.ink_soft, pal.ink, amt)
        };
        (bg, Some(border), fg)
    } else {
        (Color32::TRANSPARENT, None, pal.ink_soft)
    };
    if bg != Color32::TRANSPARENT || border.is_some() {
        p.rect_filled(rect, radius, bg);
        if let Some(st) = border
            && st.width > 0.0
            && st.color.a() > 0
        {
            p.rect_stroke(rect, radius, st, StrokeKind::Inside);
        }
    }
    (resp.clicked(), fg)
}

fn float_btn_label(
    p: &egui::Painter,
    rect: Rect,
    label: &str,
    font: &FontId,
    color: Color32,
    icon: Option<fn(&egui::Painter, Rect, Color32)>,
) {
    let tw = text_size_from_painter(p, label, font);
    let total = ICON_FLOAT + FLOAT_TEXT_GAP + tw;
    let start = rect.center().x - total * 0.5;
    if let Some(paint) = icon {
        paint(
            p,
            Rect::from_center_size(
                Pos2::new(start + ICON_FLOAT * 0.5, rect.center().y),
                Vec2::splat(ICON_FLOAT),
            ),
            color,
        );
    }
    p.text(
        Pos2::new(start + ICON_FLOAT + FLOAT_TEXT_GAP, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        color,
    );
}

const ICON_FLOAT: f32 = 12.5;
const FLOAT_TEXT_GAP: f32 = 4.0;

fn text_size_from_painter(p: &egui::Painter, text: &str, font: &FontId) -> f32 {
    p.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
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
                    "表格设置",
                    bold(12.5),
                    pal.ink,
                );
                paint_text(
                    &hp,
                    Pos2::new(head_rect.left() + 39.0, head_rect.top() + 15.0),
                    "样式与快捷操作",
                    regular(10.5),
                    pal.muted,
                );
                ui.add_space(12.0);

                // ---------- 折叠时保留预览卡片（与代码块设置浮层同结构） ----------
                let display_cfg = table_display(ctx);
                let fold_n = display_cfg.partial_rows.clamp(1, 50);
                let fold_preview = display_cfg.partial_display;
                let (fold_card, _) = ui.allocate_exact_size(Vec2::new(274.0, 92.0), Sense::hover());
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
                    pal,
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
                let minus_r =
                    Rect::from_min_size(Pos2::new(step_x, ctrl_top), Vec2::new(24.0, 26.0));
                let val_r =
                    Rect::from_min_size(Pos2::new(step_x + 24.0, ctrl_top), Vec2::new(28.0, 26.0));
                let plus_r =
                    Rect::from_min_size(Pos2::new(step_x + 52.0, ctrl_top), Vec2::new(24.0, 26.0));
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

                // ---------- 多列横向滚动（列数超过 5 列时显示滚动条） ----------
                let hscroll_on = display_cfg.hscroll_over_five;
                let (hscroll_card, _) = ui.allocate_exact_size(Vec2::new(274.0, 58.0), Sense::hover());
                let sp = ui.painter().clone();
                sp.rect_filled(hscroll_card, 11.0, pal.pill);
                sp.rect_stroke(
                    hscroll_card,
                    11.0,
                    Stroke::new(1.0, pal.pill_line),
                    StrokeKind::Inside,
                );
                paint_text(
                    &sp,
                    Pos2::new(hscroll_card.left() + 10.0, hscroll_card.top() + 10.0),
                    "多列横向滚动",
                    bold(11.5),
                    pal.ink,
                );
                let hscroll_sw_rect = Rect::from_min_size(
                    Pos2::new(hscroll_card.right() - 10.0 - 36.0, hscroll_card.top() + 7.0),
                    Vec2::new(36.0, 21.0),
                );
                if paint_switch(
                    ui,
                    hscroll_sw_rect,
                    Id::unique(("tbl_pop_hscroll_switch", idx)),
                    hscroll_on,
                    pal,
                ) {
                    out.set_hscroll_over_five = Some(!hscroll_on);
                }
                paint_text(
                    &sp,
                    Pos2::new(hscroll_card.left() + 10.0, hscroll_card.top() + 32.0),
                    "超过 5 列时显示横向滚动条，可左右拖动查看全部列",
                    regular(10.0),
                    pal.muted,
                );
                ui.add_space(8.0);

                // ---------- 折叠全部表格 / 展开全部表格 ----------
                let (act_row, _) = ui.allocate_exact_size(Vec2::new(274.0, 31.0), Sense::hover());
                let act_gap = 6.0;
                let act_bw = (274.0 - act_gap) * 0.5;
                for (i, (label, fold)) in [("折叠全部表格", true), ("展开全部表格", false)]
                    .iter()
                    .enumerate()
                {
                    let br = Rect::from_min_size(
                        Pos2::new(
                            act_row.left() + i as f32 * (act_bw + act_gap),
                            act_row.top(),
                        ),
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
                    ap.rect_filled(br, 9.0, if hov { pal.primary_soft } else { pal.pill });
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
                let (ex_card, _) =
                    ui.allocate_exact_size(Vec2::new(274.0, TBL_EXPORT_CARD_H), Sense::hover());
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
                exp.rect_filled(ex_card, 11.0, mix(pal.pill, pal.primary_soft, 0.6 * ex_ht));
                exp.rect_stroke(
                    ex_card,
                    11.0,
                    Stroke::new(1.0, mix(pal.pill_line, pal.primary, 0.36 * ex_ht)),
                    StrokeKind::Inside,
                );
                let ex_ic = Rect::from_min_size(
                    Pos2::new(
                        ex_card.left() + 10.0,
                        ex_card.top() + (TBL_EXPORT_CARD_H - 28.0) * 0.5,
                    ),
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
                exp.rect_filled(ex_btn, 8.0, mix(pal.primary, pal.primary2, ex_ht * 0.55));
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
                    "打开设置的表格页",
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
                .map(|cell| cell.replace(['\t', '\r', '\n'], " ").trim().to_string())
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::*;
    use crate::geometry::*;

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

    /// 表格右上角悬浮操作盒：只保留「复制 / 删除 / 折叠 / 设置」，按钮顺序正确、
    /// 删除与折叠之间有竖分隔线，并贴在表格表头右上角（不再有表格标签与顶部 44px 工具条）。
    #[test]
    fn floating_bar_shows_compact_actions_at_table_top_right() {
        let theme = Theme::get(ThemeKind::Light);
        let pal = TablePalette::new(false);
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 300.0));
        let table_rect = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(820.0, 120.0));
        let header_rect = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(820.0, 34.0));
        let mut bar_rect: Option<Rect> = None;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let res = table_float_bar(
                        ui,
                        &theme,
                        TableFloatParams {
                            idx: 0,
                            folded: false,
                            table_rect,
                            header_rect,
                        },
                    );
                    bar_rect = res.bar_rect;
                });
            },
        );
        out.textures_delta.clear();
        let mut flat: Vec<&egui::Shape> = Vec::new();
        for cs in &out.shapes {
            flatten_shape(&cs.shape, &mut flat);
        }
        let mut texts: Vec<String> = Vec::new();
        for s in &flat {
            if let egui::Shape::Text(t) = s {
                texts.push(t.galley.text().to_string());
            }
        }
        let has = |label: &str| texts.iter().any(|t| t == label);
        for label in ["复制", "删除", "折叠"] {
            assert!(has(label), "悬浮操作盒应包含「{label}」：{texts:?}");
        }
        for removed in [
            "表格", "+ 行", "− 行", "+ 列", "− 列", "左对齐", "居中", "右对齐", "标题",
        ] {
            assert!(
                !texts.iter().any(|t| t == removed || t.contains(removed)),
                "悬浮操作盒不应显示「{removed}」：{texts:?}"
            );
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
        let copy_text = text_rect("复制");
        let del_text = text_rect("删除");
        let fold_text = text_rect("折叠");
        assert!(
            copy_text.max.x < del_text.min.x && del_text.max.x < fold_text.min.x,
            "按钮顺序应为复制、删除、折叠：copy={copy_text:?} del={del_text:?} fold={fold_text:?}"
        );
        // 删除与折叠之间的竖向分隔线。
        let cy = fold_text.center().y;
        let divider = flat
            .iter()
            .filter_map(|s| match s {
                egui::Shape::LineSegment { points, stroke } => {
                    let [a, b] = points;
                    ((a.x - b.x).abs() < 0.1 && (a.y - b.y).abs() >= 10.0).then_some((
                        a.x,
                        a.y.min(b.y),
                        a.y.max(b.y),
                        stroke.width,
                    ))
                }
                _ => None,
            })
            .find(|(x, ..)| *x > del_text.max.x && *x < fold_text.min.x)
            .expect("删除与折叠之间应绘制竖向分隔线");
        assert!((0.8..=1.4).contains(&divider.3), "分隔竖线应是细线");
        assert!(
            (divider.1 - cy).abs() < 9.5 && (divider.2 - cy).abs() < 9.5,
            "分隔线应落在操作盒垂直中心附近"
        );
        // 操作盒贴表头右上角：按钮行中心与表头中心接近，按钮文字整体靠右半区。
        assert!(
            (cy - header_rect.center().y).abs() <= 6.0,
            "按钮应与表头垂直对齐：cy={cy} header={header_rect:?}"
        );
        assert!(
            fold_text.max.x > table_rect.center().x + 150.0,
            "按钮应位于表格右上角：fold={fold_text:?} table={table_rect:?}"
        );
        // 操作盒贴表格右缘、且完整落在表头行高度内，齿轮留在折叠右侧的盒内空间。
        let bar = bar_rect.expect("应返回悬浮操作盒矩形");
        assert!((bar.height() - 28.0).abs() < 0.5, "操作盒高度应为 28：{bar:?}");
        assert!(
            (bar.right() - (table_rect.right() - 10.0)).abs() < 1.0,
            "操作盒右缘应贴表格右侧内缘：bar={bar:?} table={table_rect:?}"
        );
        assert!(
            bar.top() >= header_rect.top() - 0.1
                && bar.bottom() <= header_rect.bottom() + 0.1,
            "操作盒应落在表头行内：bar={bar:?} header={header_rect:?}"
        );
        assert!(
            fold_text.max.x + 30.0 < bar.right(),
            "折叠按钮右侧应留出齿轮按钮空间：fold={fold_text:?} bar={bar:?}"
        );
        let _ = pal;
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
