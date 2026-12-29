//! Author: aurelianus <aurelianus@126.com>

//! 渲染层：把 AST 画成富文本 / 表格 / 代码块 / 流程图 / 图片。
//!
//! 非活动块走这里；活动块由 editor 用 TextEdit 显示源码，形成 Hybrid View。
//!
//! 子模块：`inline` 行内排版，`block` 块级分派，`syntax` 代码着色，
//! `diagram` 各类 Mermaid 图表，`media` 图片，`video` 视频卡片，`attachment` 附件卡片，
//! `language` 语言下拉，`frames` 外框样式。

use crate::ast::*;
use crate::document::OutlineItem;
use crate::theme::Theme;
use crate::workspace;
use egui::text::{LayoutJob, TextFormat};
use egui::{self, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod attachment;
mod block;
mod embed;
mod inline;
mod lists;
mod media;
pub use self::embed::paint_embed_glyph;
pub use markd_ui_chart::{diagram, frames::*};
#[cfg(test)]
mod tests;
mod video;
mod yfm;

pub use self::{attachment::*, diagram::*, video::*, yfm::*};
pub use self::{block::*, inline::*, lists::*, media::*};
pub use markd_ui_table::{
    TABLE_BAR_RECT_KEY, TABLE_MIN_COL_WIDTH, TableBarIcon, TableBarOut, TableFloatParams, dismiss_table_settings_pop,
    apply_table_scroll_style,
    TableColDrag, TableDisplayConfig, TablePalette, TableResizeOutcome, normalize_table_row_rects,
    table_scroll_content_width,
    paint_table_grid_lines, paint_table_rounded_frame, paint_table_sticky_header,
    set_table_bar_visible, set_table_display, table_float_bar, table_bar_rect_id, table_bar_visible,
    table_caption_ui, table_cell_fill, table_col_drag_widths, table_col_resize_busy,
    table_column_resize_ui, table_column_widths, table_column_widths_weighted, table_display,
    table_edge_plus_menu, table_fold_is_partial, table_image_svg, table_palette,
    table_partial_footer, table_text_size, table_tsv, table_visible_data_rows_for,
};

// 代码域实现全部来自 `markd-ui-code`；这里把同名模块与公开项重新挂回 `render::*`，
// 让 `markd-ui-render` / `markd-ui-editor` / `markd-ui` 的既有路径保持不变。
pub use markd_ui_code::panel::{CodeRenderEnv, render_code_group, render_code_panel};
pub use markd_ui_code::{
    code_image, code_ui, codeblock, frames, inline_code, language, mask_view, syntax,
};
pub use markd_ui_code::{
    code_image::*, code_ui::*, codeblock::*, frames::*, inline_code::*, language::*, mask_view::*,
    syntax::*,
};
// 公式能力全部来自 `markd-core-math` crate；这里显式重导出，保持渲染层既有路径
// （`markd_ui_render::render::render_formula` / `MathDisplay` / `MathBuild` 等）兼容。
pub use markd_core_math::{
    ArrowKind, BLOCK_SYMBOLS, ByteMathMatch, CHEM_SYMBOLS, CHEM_TEMPLATES, CharMathMatch,
    ChemCategory, ChemLayout, ChemOp, ChemPalette, ChemTemplate, CommonFormula, DISPLAY_FONT_SIZE,
    DISPLAY_TEMPLATE, DisplayMathBlock, FORMULA_ICON, FORMULA_LABEL, FORMULA_TOOLTIP, FormulaCache,
    FormulaInsertKind, FormulaStage, FormulaSymbol, FormulaTemplate, INLINE_TEMPLATE,
    INLINE_TEMPLATES, InlineMathRun, InlineTemplate, LegacyPng, MATH_MARKER_BASE, MathBuild,
    MathDisplay, MathForm, MathMatch, RenderedMath, SUPPORT_CARET_MATH, TOTAL_FORMULA_TEMPLATES,
    block_formula_template, block_latex, chem_block_template, chem_layout, chem_markdown_block,
    chem_preview_font_size, chem_source_ce, chem_templates, chem_tex, common_formulas,
    convert_latex_delimiters, display_math_tex, formula_count, formula_markdown_block,
    has_latex_delimiters, inline_math_tex, is_chem_latex, math_image_shapes, math_pretty,
    normalize_chem, normalize_latex_delimiters, normalize_math_paste, paint_display_chem,
    paint_display_math, parse_display_math_block, render_formula, render_math_png,
    scan_inline_math_bytes, scan_inline_math_chars, split_tag, templates_in_topic,
    transform_shapes, translate_shapes, unwrap_ce, validate_chem, validate_tex,
};
pub use markd_ui_shared::{
    Action, BLANK_ROW_HEIGHT, cross_sel_chars, cursor_index_at_pos, grapheme_end_at,
    grapheme_span_around, grapheme_span_at, layout_label, pointer_on_ui_layer, press_cells,
    selection_shapes, underline_shapes, word_bounds_graphemes,
};

/// 当前被点击选中的分割线块下标：由编辑器每帧写入，渲染层据此画圆角选中底。
const ACTIVE_RULE_ID: &str = "markd_active_rule_block_frame";

/// 写入本帧处于选中态的分割线块下标（`None` 表示没有选中分割线）。
pub fn set_active_rule(ctx: &egui::Context, idx: Option<usize>) {
    let value = idx.unwrap_or(usize::MAX);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(ACTIVE_RULE_ID), value));
}

/// 读取本帧被选中的分割线块下标。
pub(crate) fn active_rule(ctx: &egui::Context) -> Option<usize> {
    ctx.data(|d| {
        d.get_temp::<usize>(egui::Id::unique(ACTIVE_RULE_ID))
            .filter(|&v| v != usize::MAX)
    })
}

/// 引用块内边距（对齐参考网页 `blockquote{padding:13px 18px}`）。
pub const QUOTE_PAD_X: f32 = 18.0;
pub const QUOTE_PAD_Y: f32 = 13.0;

/// 引用左侧竖线相对正文列左缘的缩进：顶层引用（level=1）直接顶格对齐
/// 正文/标题左缘，不再整体右移 8px；嵌套引用每多一层才缩进 8px。
pub fn quote_indent(level: usize) -> f32 {
    level.saturating_sub(1).min(4) as f32 * 8.0
}

pub struct RenderEnv<'a> {
    pub theme: &'a Theme,
    pub ctx: &'a egui::Context,
    pub images: &'a mut ImageCache,
    pub base_dir: Option<&'a Path>,
    pub outline: &'a [OutlineItem],
    pub actions: &'a mut Vec<Action>,
    /// 正文排版宽度。显式传给每个文本块，避免在横向布局里
    /// Label 退回 `Extend`（无限宽）后长段落永远不换行。
    pub max_width: f32,
    /// 当前跨块选区 (锚块, 锚字符, 头块, 头字符)：渲染态块用它画选中底色。
    pub cross_sel: Option<(usize, usize, usize, usize)>,
    /// 已折叠的代码块下标集合：折叠态的代码块只画一个「展开」按钮和提示行。
    pub folded: &'a HashSet<usize>,
    /// 代码组当前显示的标签下标（由编辑器状态传入，越界时钳到最后一个）。
    pub group_tab: usize,
    /// 代码块 / 代码组是否自动换行（全局偏好，由配置注入）。
    pub code_wrap: bool,
    /// 引用块是否是连续引用组的第一 / 最后一行（首行加上内边距、末行加下内边距）。
    pub quote_first: bool,
    pub quote_last: bool,
}
