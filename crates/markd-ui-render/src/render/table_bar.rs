//! 表格快捷工具条与齿轮设置浮层。
//!
//! 渲染态与编辑态共用这一套绘制逻辑，颜色、尺寸和交互按
//! `table-block-preview.html` 对齐：顶部 44px 工具条（表格标签、+行/−行/+列/−列、
//! 对齐分段、复制、删除表格、设置齿轮）以及齿轮打开的 `.tbl-pop` 浮层。

use crate::ast::Align;
use crate::theme::{Theme, ThemeKind};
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
                    let a = (start_deg + (end_deg - start_deg) * k as f32 / steps as f32)
                        .to_radians();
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

fn paint_text(
    p: &egui::Painter,
    pos: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) -> Vec2 {
    let g = p.layout_no_wrap(text.to_owned(), font, color);
    let size = g.size();
    p.galley(pos, g, color);
    size
}

// ---------------- 图标（24 网格等比绘制） ----------------

fn gp(origin: Pos2, size: f32, x: f32, y: f32) -> Pos2 {
    origin + Vec2::new(x * size / 24.0, y * size / 24.0)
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

fn paint_align_icon(p: &egui::Painter, rect: Rect, color: Color32, a: Align) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new((1.8 * s / 24.0).max(1.1), color);
    let (x0, x1) = match a {
        Align::Left => (4.0, 20.0),
        Align::Center => (4.0, 20.0),
        Align::Right => (4.0, 20.0),
    };
    let (y0, y1, y2, y3) = (7.0, 10.6, 13.4, 17.0);
    let line = |y: f32, xa: f32, xb: f32| {
        p.line_segment([gp(o, s, xa, y), gp(o, s, xb, y)], sw);
    };
    match a {
        Align::Left => {
            line(y0, x0, x1);
            line(y1, x0, 14.0);
            line(y2, x0, x1);
            line(y3, x0, 14.0);
        }
        Align::Center => {
            line(y0, 4.0, 20.0);
            line(y1, 7.5, 16.5);
            line(y2, 4.0, 20.0);
            line(y3, 7.5, 16.5);
        }
        Align::Right => {
            line(y0, x0, x1);
            line(y1, 10.0, x1);
            line(y2, x0, x1);
            line(y3, 10.0, x1);
        }
    }
}

fn paint_copy_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(12.0);
    let o = rect.center() - Vec2::splat(s / 2.0);
    let sw = Stroke::new(1.25, color);
    let back = Rect::from_min_max(gp(o, s, 3.0, 7.0), gp(o, s, 15.0, 21.0));
    p.rect_stroke(back, 1.6, sw, StrokeKind::Inside);
    let front = Rect::from_min_max(gp(o, s, 8.0, 3.0), gp(o, s, 20.0, 17.0));
    p.rect_filled(front, 1.6, Color32::TRANSPARENT);
    p.rect_stroke(front, 1.6, sw, StrokeKind::Inside);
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

fn paint_gear_icon(p: &egui::Painter, rect: Rect, color: Color32, angle: f32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    let sw = Stroke::new(1.45, color);
    p.circle_stroke(c, r * 0.34, sw);
    p.circle_stroke(c, r * 0.56, sw);
    for i in 0..8 {
        let a = angle + i as f32 * std::f32::consts::TAU / 8.0;
        let d = Vec2::new(a.cos(), a.sin());
        p.line_segment([c + d * (r * 0.58), c + d * (r * 0.88)], Stroke::new(1.7, color));
    }
}

fn paint_info_icon(p: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    let sw = Stroke::new(1.35, color);
    p.circle_stroke(c, r * 0.78, sw);
    p.line_segment([c + Vec2::new(0.0, r * 0.08), c + Vec2::new(0.0, r * 0.5)], sw);
    p.circle_filled(c - Vec2::new(0.0, r * 0.32), 0.95, color);
}

fn paint_arrow_right(p: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let h = rect.height() * 0.28;
    let w = rect.width() * 0.30;
    p.line_segment([c + Vec2::new(-w, -h), c + Vec2::new(w, 0.0)], Stroke::new(1.4, color));
    p.line_segment([c + Vec2::new(-w, h), c + Vec2::new(w, 0.0)], Stroke::new(1.4, color));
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
    pub aligns: &'a [Align],
    pub show_bar: bool,
}

#[derive(Default)]
pub struct TableBarOut {
    pub op: Option<TableOp>,
    pub copy: bool,
    pub delete: bool,
    pub set_show: Option<bool>,
    pub open_settings: bool,
    pub notify: Option<String>,
}

fn interact_btn(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    enabled: bool,
    tip: &str,
) -> (bool, bool) {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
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
        p.rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, pal.line),
            StrokeKind::Inside,
        );
    }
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
        return out;
    }
    let width = ui.available_width().max(360.0);
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::hover());
    let p = ui.painter().clone();
    let bar_fill = mix(
        pal.card,
        pal.primary,
        if pal.dark { 0.045 } else { 0.035 },
    );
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
    p.galley(Pos2::new(x + 22.0, cy - lead_g.size().y / 2.0), lead_g.clone(), pal.ink_soft);
    x += 22.0 + lead_g.size().x + 6.0;

    // 分隔条
    let sep = |x: &mut f32| {
        p.line_segment(
            [
                Pos2::new(*x + 5.5, cy - 7.5),
                Pos2::new(*x + 5.5, cy + 7.5),
            ],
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

    // +行 / −行 / +列 / −列
    let draw_op_btn = |ui: &mut Ui,
                       x: &mut f32,
                       id_name: &str,
                       plus: bool,
                       label: &str,
                       enabled: bool,
                       tip: &str|
     -> bool {
        let sign = if plus { "+" } else { "−" };
        let dim = if enabled { 1.0 } else { 0.34 };
        let make_job = || {
            let mut job = LayoutJob::default();
            job.append(
                sign,
                0.0,
                TextFormat {
                    font_id: bold(13.5),
                    color: pal.alpha(pal.primary, dim),
                    ..Default::default()
                },
            );
            job.append(
                &format!(" {label}"),
                0.0,
                TextFormat {
                    font_id: btn_font.clone(),
                    color: if enabled {
                        pal.ink_soft
                    } else {
                        pal.alpha(pal.ink_soft, 0.34)
                    },
                    ..Default::default()
                },
            );
            job
        };
        let job_for_w = make_job();
        let gw = ui.painter().layout_job(job_for_w).size().x;
        let w = 8.0 + gw + 8.0;
        let rect = Rect::from_min_size(Pos2::new(*x, cy - 14.0), Vec2::new(w, 28.0));
        *x += w + 4.0;
        let id = Id::unique(("tbl_bar_op", params.idx, id_name));
        let (hovered, clicked) = interact_btn(ui, rect, id, enabled, tip);
        paint_btn_bg(&p, rect, &pal, hovered, None);
        let g = p.layout_job(make_job());
        let gs = g.size();
        p.galley(
            Pos2::new(rect.left() + 8.0, cy - gs.y / 2.0),
            g,
            pal.ink_soft,
        );
        clicked
    };

    // 左键列；把这些按钮的宽度算出来，供窄宽度时压缩间距
    let row_add_tip = if active.is_some_and(|(r, _)| r >= 1) {
        "在当前行下方插入一行"
    } else {
        "在表格末尾插入一行"
    };
    let row_del_tip = if data_rows <= 1 {
        "至少保留一行数据"
    } else if active.is_some_and(|(r, _)| r >= 1) {
        "删除当前行（未选中时删除最后一行）"
    } else {
        "删除最后一行数据"
    };
    let col_add_tip = if active.is_some() {
        "在当前列右侧插入一列"
    } else {
        "在表格右侧插入一列"
    };
    let col_del_tip = if params.cols <= 1 {
        "至少保留一列数据"
    } else if active.is_some() {
        "删除当前列（未选中时删除最后一列）"
    } else {
        "删除最后一列"
    };

    if draw_op_btn(ui, &mut x, "add_row", true, "行", true, row_add_tip) {
        let target = active
            .filter(|(r, _)| *r >= 1)
            .map(|(r, _)| r)
            .unwrap_or(data_rows);
        out.op = Some(TableOp::InsertRow(target));
        out.notify = Some("已插入一行".to_string());
    }
    if draw_op_btn(
        ui,
        &mut x,
        "del_row",
        false,
        "行",
        data_rows > 1,
        row_del_tip,
    ) {
        let target = active
            .filter(|(r, _)| *r >= 1)
            .map(|(r, _)| r)
            .unwrap_or(data_rows);
        out.op = Some(TableOp::DeleteRow(target));
        out.notify = Some("已删除一行".to_string());
    }
    if draw_op_btn(ui, &mut x, "add_col", true, "列", true, col_add_tip) {
        let target = active_col.unwrap_or(params.cols.saturating_sub(1)).min(params.cols.saturating_sub(1));
        out.op = Some(TableOp::InsertCol(target));
        out.notify = Some("已在右侧插入一列".to_string());
    }
    if draw_op_btn(
        ui,
        &mut x,
        "del_col",
        false,
        "列",
        params.cols > 1,
        col_del_tip,
    ) {
        let target = active_col.unwrap_or(params.cols.saturating_sub(1)).min(params.cols.saturating_sub(1));
        out.op = Some(TableOp::DeleteCol(target));
        out.notify = Some("已删除一列".to_string());
    }
    x -= 4.0;
    sep(&mut x);
    x += 4.0;

    // 对齐分段控件
    let current_align = active_col
        .and_then(|c| params.aligns.get(c).copied())
        .or_else(|| params.aligns.first().copied())
        .unwrap_or(Align::Left);
    let align_entries = [
        (Align::Left, "左对齐", "左对齐"),
        (Align::Center, "居中", "居中对齐"),
        (Align::Right, "右对齐", "右对齐"),
    ];
    let gap = 2.0;
    let aw: Vec<f32> = align_entries
        .iter()
        .map(|(_, label, _)| 7.0 + 12.0 + 4.0 + text_size(ui, label, &bold(11.0)) + 7.0)
        .collect();
    let seg_w = 2.0 + 2.0 + aw.iter().sum::<f32>() + gap * 2.0;
    let seg_rect = Rect::from_min_size(Pos2::new(x, cy - 14.0), Vec2::new(seg_w, 28.0));
    p.rect_filled(seg_rect, 9.0, pal.pill);
    p.rect_stroke(
        seg_rect,
        9.0,
        Stroke::new(1.0, pal.pill_line),
        StrokeKind::Inside,
    );
    let mut ax = x + 3.0;
    for (i, (al, label, toast_label)) in align_entries.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(ax, cy - 11.0), Vec2::new(aw[i], 22.0));
        ax += aw[i] + gap;
        let selected = current_align == *al;
        let id = Id::unique(("tbl_bar_align", params.idx, i));
        let tip = if active.is_some() {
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
            p.rect_filled(r, 7.0, fill);
            p.rect_stroke(r, 7.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
        } else if hovered {
            p.rect_filled(r, 7.0, pal.hover);
        }
        let color = if selected {
            pal.primary
        } else if hovered {
            pal.ink_soft
        } else {
            pal.muted
        };
        paint_align_icon(
            &p,
            Rect::from_center_size(Pos2::new(r.left() + 7.0 + 6.0, cy), Vec2::splat(12.0)),
            color,
            *al,
        );
        let g = p.layout_no_wrap(label.to_string(), bold(11.0), color);
        p.galley(
            Pos2::new(r.left() + 7.0 + 12.0 + 4.0, cy - g.size().y / 2.0),
            g,
            color,
        );
        if clicked {
            if let Some(col) = active_col {
                out.op = Some(TableOp::SetAlignCol(col, *al));
                out.notify = Some(format!("第 {} 列已设为{}", col + 1, toast_label));
            } else {
                out.op = Some(TableOp::SetAlign(*al));
                out.notify = Some(format!("整表已设为{}", toast_label));
            }
        }
    }
    x = seg_rect.right() + 4.0;

    // 右侧按钮从右向左排：齿轮、删除表格、复制
    let copy_font = btn_font.clone();
    let copy_label_w = text_size(ui, "复制", &copy_font);
    let copied_label_w = text_size(ui, "已复制", &copy_font);
    let copy_w = 8.0 + 13.0 + 4.0 + copy_label_w.max(copied_label_w) + 8.0;
    let del_w = 8.0 + 13.0 + 4.0 + text_size(ui, "删除表格", &copy_font) + 8.0;
    let gear_w = 28.0;
    let gear_rect = Rect::from_min_size(
        Pos2::new(bar_rect.right() - 9.0 - gear_w, cy - 14.0),
        Vec2::new(gear_w, 28.0),
    );
    let del_rect = Rect::from_min_size(
        Pos2::new(gear_rect.left() - 4.0 - del_w, cy - 14.0),
        Vec2::new(del_w, 28.0),
    );
    let copy_rect = Rect::from_min_size(
        Pos2::new(del_rect.left() - 4.0 - copy_w, cy - 14.0),
        Vec2::new(copy_w, 28.0),
    );

    let now = ctx.input(|i| i.time);
    let copied = ctx
        .data(|d| d.get_temp::<f64>(copied_key(params.idx)))
        .is_some_and(|t| now - t < 1.5);
    if copied {
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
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
        if copied { "已复制" } else { "复制表格内容（含表头）" },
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
                Pos2::new(copy_rect.left() + 8.0 + 6.5, cy),
                Vec2::splat(13.0),
            ),
            pal.green,
        );
        let g = p.layout_no_wrap("已复制".to_owned(), copy_font.clone(), pal.green);
        p.galley(
            Pos2::new(
                copy_rect.left() + 8.0 + 13.0 + 4.0,
                cy - g.size().y / 2.0,
            ),
            g,
            pal.green,
        );
    } else {
        paint_btn_bg(&p, copy_rect, &pal, copy_hover, None);
        paint_copy_icon(
            &p,
            Rect::from_center_size(
                Pos2::new(copy_rect.left() + 8.0 + 6.5, cy),
                Vec2::splat(13.0),
            ),
            pal.ink_soft,
        );
        let g = p.layout_no_wrap("复制".to_owned(), copy_font.clone(), pal.ink_soft);
        p.galley(
            Pos2::new(
                copy_rect.left() + 8.0 + 13.0 + 4.0,
                cy - g.size().y / 2.0,
            ),
            g,
            pal.ink_soft,
        );
    }
    if copy_click && !copied {
        ctx.data_mut(|d| d.insert_temp(copied_key(params.idx), now));
        out.copy = true;
        ctx.request_repaint_after(std::time::Duration::from_millis(1560));
    }

    // 删除表格
    let del_id = Id::unique(("tbl_bar_del", params.idx));
    let (del_hover, del_click) = interact_btn(
        ui,
        del_rect,
        del_id,
        true,
        "删除表格（可在设置中重新插入）",
    );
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
            Pos2::new(del_rect.left() + 8.0 + 6.5, cy),
            Vec2::splat(13.0),
        ),
        del_color,
    );
    let g = p.layout_no_wrap("删除表格".to_owned(), copy_font.clone(), del_color);
    p.galley(
        Pos2::new(
            del_rect.left() + 8.0 + 13.0 + 4.0,
            cy - g.size().y / 2.0,
        ),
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
        table_settings_pop(
            &ctx,
            &pal,
            params.idx,
            gear_rect,
            &mut out,
        );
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

fn paint_switch(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    on: bool,
    pal: &TablePalette,
) -> bool {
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
        Stroke::new(1.0, if on { Color32::TRANSPARENT } else { pal.pill_line }),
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
    let down = gear_rect.bottom() + 230.0 < screen.bottom();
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
                let (head_rect, _) =
                    ui.allocate_exact_size(Vec2::new(274.0, 30.0), Sense::hover());
                let hp = ui.painter().clone();
                let icon_rect = Rect::from_min_size(
                    head_rect.min,
                    Vec2::splat(30.0),
                );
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
                let toggled = paint_switch(
                    ui,
                    sw_rect,
                    Id::unique(("tbl_pop_switch", idx)),
                    true,
                    pal,
                );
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
                let (desc_rect, _) = ui.allocate_exact_size(
                    Vec2::new(274.0, desc_g.size().y),
                    Sense::hover(),
                );
                ui.painter()
                    .galley(desc_rect.min, desc_g, pal.ink_soft);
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
                let (note_rect, _) = ui.allocate_exact_size(
                    Vec2::new(274.0, note_h),
                    Sense::hover(),
                );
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

                // 底部分隔线与「在设置中管理」
                let (foot_rect, _) =
                    ui.allocate_exact_size(Vec2::new(274.0, 33.0), Sense::hover());
                let fp = ui.painter().clone();
                fp.line_segment(
                    [
                        Pos2::new(foot_rect.left(), foot_rect.top() + 0.5),
                        Pos2::new(foot_rect.right(), foot_rect.top() + 0.5),
                    ],
                    Stroke::new(1.0, pal.line),
                );
                let link_w = 7.0
                    + text_size(ui, "在设置中管理", &bold(11.0))
                    + 4.0
                    + 10.0
                    + 7.0;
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
pub fn table_tsv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    cell.split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}