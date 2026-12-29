//! 表格显示配置、可见性与配色。
//!
//! 渲染态与编辑态共用：显示开关、折叠可见行数、斑马纹 / 边框配置、
//! 单元格底色与 `TablePalette`。

use crate::theme::{Theme, ThemeKind};
use crate::workspace::TableBorderStyle;
use egui::{Color32, Id};

pub const TABLE_BAR_VISIBLE_KEY: &str = "markd_table_bar_visible_v1";

pub fn table_bar_visible_id() -> Id {
    Id::unique(TABLE_BAR_VISIBLE_KEY)
}

/// 表格右上角悬浮操作盒开关（由编辑器从 `Config.table_quick_bar` 注入）；未注入时默认显示。
pub fn table_bar_visible(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(table_bar_visible_id()).unwrap_or(true))
}

pub fn set_table_bar_visible(ctx: &egui::Context, visible: bool) {
    ctx.data_mut(|d| d.insert_temp(table_bar_visible_id(), visible));
}

/// 渲染层读取的表格外观/行为配置；由 app 层从 `Config` 注入到 egui 临时数据。
/// 未注入时使用与 `Config::default()` 一致的默认值，方便渲染层单测直接跑。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableDisplayConfig {
    pub zebra: bool,
    pub border: TableBorderStyle,
    pub smart_width: bool,
    pub freeze_header: bool,
    /// 列数超过 5 列时启用横向滚动条。
    pub hscroll_over_five: bool,
    pub partial_display: bool,
    pub partial_rows: usize,
    /// 表格单元格字号（px）；`0.0` 表示跟随当前主题的正文普通段落字号。
    pub font_size: f32,
}

impl Default for TableDisplayConfig {
    fn default() -> Self {
        Self {
            zebra: true,
            border: TableBorderStyle::All,
            smart_width: true,
            freeze_header: true,
            hscroll_over_five: true,
            partial_display: true,
            partial_rows: 10,
            font_size: 0.0,
        }
    }
}

/// 表格「多列横向滚动」时的滚动条样式：在编辑区外层已隐藏系统滚动条的前提下，
/// 为表格单独恢复一条清晰的横向悬浮滚动条，滑块跟随主题色。
pub fn apply_table_scroll_style(ui: &mut egui::Ui, theme: &Theme) {
    let s = &mut ui.spacing_mut().scroll;
    s.floating = true;
    s.bar_width = 8.0;
    s.floating_width = 4.0;
    s.floating_allocated_width = 8.0;
    s.bar_inner_margin = 0.0;
    s.bar_outer_margin = 0.0;
    s.handle_min_length = 28.0;
    s.foreground_color = true;
    s.dormant_background_opacity = 0.0;
    s.active_background_opacity = 0.0;
    s.interact_background_opacity = 0.0;
    // 滑块颜色统一由主题 `dim` 向背景 / 正文淡出推导，并压低不透明度；
    // 不能直接用 `text`（浅色主题是纯黑）或往 `text` 混太多，
    // 否则指针悬停 / 拖动时滑块会变成一条扎眼的黑条。
    s.dormant_handle_opacity = 0.68;
    s.active_handle_opacity = 0.80;
    s.interact_handle_opacity = 0.90;
    s.fade.strength = 0.0;
    let v = &mut ui.visuals_mut().widgets;
    v.inactive.fg_stroke.color = theme.dim.lerp_to_gamma(theme.bg, 0.18);
    v.hovered.fg_stroke.color = theme.dim.lerp_to_gamma(theme.bg, 0.06);
    v.active.fg_stroke.color = theme.dim.lerp_to_gamma(theme.text, 0.18);
    let radius = egui::CornerRadius::same(4);
    v.inactive.corner_radius = radius;
    v.hovered.corner_radius = radius;
    v.active.corner_radius = radius;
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
/// 当前表格实际使用的字号：配置里给了正数就用它，否则跟随正文普通段落并自动小一档。
pub fn table_text_size(theme: &Theme, display: &TableDisplayConfig) -> f32 {
    if display.font_size.is_finite() && display.font_size > 0.5 {
        display.font_size.clamp(10.0, 36.0)
    } else {
        crate::workspace::table_font_size_for_body(theme.paragraph.size)
    }
}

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

pub(crate) fn copied_key(idx: usize) -> Id {
    Id::unique(("markd_table_copied_at", idx))
}

pub(crate) fn pop_key() -> Id {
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

pub(crate) fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round().clamp(0.0, 255.0) as u8)
}

pub(crate) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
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
