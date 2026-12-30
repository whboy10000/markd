//! 高级选项卡三个公式按钮的模态弹窗（1:1 对齐参考页 `markdown-toolbar.html`）：
//！
//! * **行内公式**（`__fxOpenInline`）：`$...$` 输入 + 6 个快捷模板 + 行内效果预览。
//! * **代码块公式**（`__fxOpenBlock`）：6 个学段 × 125 条模板 + TeX 编辑区 +
//!   快捷符号 + 实时预览 + 编号开关。
//! * **化学公式**（`__fxOpenChem`）：初中 / 高中 / 大学 / 硕士 / 博士五阶段反应模板 + 反应式编辑区 +
//!   化学快捷符号 + 实时预览，统一用 RaTeX mhchem 的 `\ce{...}` 渲染。
//!
//! 三个弹窗共用遮罩、卡片、头部、底部状态与主按钮骨架；化学弹窗复用代码块
//! 弹窗骨架并换成青色系主题。

use super::completion::{
    FormulaCompletionKind, FormulaCompletionSnapshot, FormulaGhost,
    token_hash as formula_token_hash,
};
use super::dialogs::image_insert::paint_soft_shadow;
use super::paint::{
    lerp_color, paint_gradient_rounded, paint_gradient3_rounded, paint_vertical_gradient_rounded,
};
use crate::render::{
    BLOCK_SYMBOLS, CHEM_SYMBOLS, ChemCategory, ChemPalette, FormulaCache, FormulaStage,
    FormulaSymbol, INLINE_TEMPLATES, MathDisplay, TOTAL_FORMULA_TEMPLATES, chem_layout,
    chem_preview_font_size, chem_source_ce, chem_templates, common_formulas, formula_count,
    formula_markdown_block, normalize_chem, split_tag, transform_shapes, unwrap_ce, validate_chem,
    validate_tex,
};
use crate::theme::Theme;
use egui::text::{CCursor, CCursorRange};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Layout, Margin, Order,
    Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioKind {
    Inline,
    Block,
    Chem,
}

impl StudioKind {
    fn is_chem(self) -> bool {
        self == Self::Chem
    }
}

fn formula_completion_kind(kind: StudioKind) -> Option<FormulaCompletionKind> {
    match kind {
        StudioKind::Inline => None,
        StudioKind::Block => Some(FormulaCompletionKind::Math),
        StudioKind::Chem => Some(FormulaCompletionKind::Chem),
    }
}

pub(crate) struct FormulaStudio {
    kind: Option<StudioKind>,
    opened_at: f64,
    // 行内
    inline_tex: String,
    inline_focus: bool,
    inline_select_all: bool,
    // 代码块
    stage: FormulaStage,
    topic: Option<String>,
    block_tex: String,
    block_num: bool,
    // 化学
    chem_cat: ChemCategory,
    chem_tex: String,
    chem_num: bool,
    /// 参考页 `.fx-mathbox.beat` 的触发时间（模板/分类/编号切换时重新播放）。
    chem_beat_at: f64,
    /// 编辑已有公式块时的目标块下标；`None` 表示工具栏新建插入。
    edit_target: Option<usize>,
    /// 公式编号内容（显示为 `(tag_text)`），默认 `1`，用户可自定义。
    tag_text: String,
    // 通用
    editor_focus: bool,
    /// 公式编辑区是否自动折行；关闭后长行进入横向滚动，可拖动底部滚动条查看。
    editor_wrap: bool,
    /// 公式编辑框当前光标字符下标 / 是否持有焦点 / 是否有选区（供续写服务校验）。
    editor_cursor: Option<usize>,
    editor_active: bool,
    editor_has_selection: bool,
    /// 本帧是否在公式编辑框里用 Tab 接受了幽灵续写（由更新循环取走并通知补全服务）。
    ghost_accepted: bool,
    list_anim_at: f64,
    copied: Option<(&'static str, f64)>,
}

impl Default for FormulaStudio {
    fn default() -> Self {
        Self {
            kind: None,
            opened_at: 0.0,
            inline_tex: String::new(),
            inline_focus: true,
            inline_select_all: false,
            stage: FormulaStage::HighSchool,
            topic: None,
            block_tex: String::new(),
            block_num: false,
            chem_cat: ChemCategory::Junior,
            chem_tex: String::new(),
            chem_num: false,
            chem_beat_at: 0.0,
            edit_target: None,
            tag_text: "1".to_string(),
            editor_focus: false,
            editor_wrap: true,
            editor_cursor: None,
            editor_active: false,
            editor_has_selection: false,
            ghost_accepted: false,
            list_anim_at: 0.0,
            copied: None,
        }
    }
}

impl FormulaStudio {
    pub fn is_open(&self) -> bool {
        self.kind.is_some()
    }

    pub(crate) fn edit_target(&self) -> Option<usize> {
        self.edit_target
    }

    pub fn close(&mut self) {
        self.kind = None;
        self.copied = None;
        self.edit_target = None;
        self.tag_text = "1".to_string();
        self.editor_cursor = None;
        self.editor_active = false;
        self.editor_has_selection = false;
        self.ghost_accepted = false;
    }

    /// 取走本帧公式编辑框接受续写的标记。
    pub(crate) fn take_ghost_accepted(&mut self) -> bool {
        std::mem::take(&mut self.ghost_accepted)
    }

    /// 采集编辑框快照交给续写服务；行内公式不参与续写。
    pub(crate) fn completion_snapshot(&self) -> Option<FormulaCompletionSnapshot> {
        let kind = self.kind?;
        let (fkind, text) = match kind {
            StudioKind::Inline => return None,
            StudioKind::Block => (FormulaCompletionKind::Math, &self.block_tex),
            StudioKind::Chem => (FormulaCompletionKind::Chem, &self.chem_tex),
        };
        Some(FormulaCompletionSnapshot {
            kind: fkind,
            edit_target: self.edit_target,
            text: text.clone(),
            cursor: self.editor_cursor?,
            focused: self.editor_active,
            has_selection: self.editor_has_selection,
        })
    }

    /// 测试用：读取化学编辑区当前文本，验证复制 / 剪切 / 粘贴后的缓冲区变化。
    #[cfg(test)]
    pub(crate) fn chem_tex_for_test(&self) -> &str {
        &self.chem_tex
    }

    /// 测试用：读取数学公式编辑区当前文本，验证回车换行等编辑行为。
    #[cfg(test)]
    pub(crate) fn block_tex_for_test(&self) -> &str {
        &self.block_tex
    }

    /// 测试用：读取公式编辑区「自动换行」开关状态。
    #[cfg(test)]
    pub(crate) fn editor_wrap_for_test(&self) -> bool {
        self.editor_wrap
    }

    /// 从渲染态公式块的「编辑」按钮进入：按块内 LaTeX 回填工作室，保存时原地更新该块。
    pub fn open_edit(&mut self, idx: usize, latex: &str) {
        let chem = crate::render::is_chem_latex(latex);
        let (clean, tag) = split_tag(latex);
        self.kind = Some(if chem {
            StudioKind::Chem
        } else {
            StudioKind::Block
        });
        self.opened_at = 0.0;
        self.copied = None;
        self.edit_target = Some(idx);
        self.tag_text = tag
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("1")
            .to_string();
        self.editor_focus = true;
        self.editor_cursor = None;
        self.editor_active = false;
        self.editor_has_selection = false;
        self.list_anim_at = 0.0;
        if chem {
            self.chem_cat = ChemCategory::Junior;
            self.chem_tex = unwrap_ce(&clean);
            self.chem_num = tag.is_some();
            self.chem_beat_at = 0.0;
        } else {
            self.stage = FormulaStage::HighSchool;
            self.topic = None;
            self.block_tex = clean.trim().to_string();
            self.block_num = tag.is_some();
        }
    }

    pub fn open(&mut self, kind: StudioKind) {
        self.kind = Some(kind);
        self.opened_at = 0.0;
        self.copied = None;
        self.edit_target = None;
        self.tag_text = "1".to_string();
        self.editor_cursor = None;
        self.editor_active = false;
        self.editor_has_selection = false;
        match kind {
            StudioKind::Inline => {
                self.inline_tex = INLINE_TEMPLATES[0].tex.to_string();
                self.inline_focus = true;
                self.inline_select_all = true;
            }
            StudioKind::Block => {
                self.stage = FormulaStage::HighSchool;
                self.topic = None;
                let first = common_formulas(self.stage)[0];
                self.block_tex = first.tex.to_string();
                self.block_num = false;
                self.editor_focus = true;
                self.list_anim_at = 0.0;
            }
            StudioKind::Chem => {
                self.chem_cat = ChemCategory::Junior;
                let first = chem_templates(self.chem_cat)[0];
                self.chem_tex = first.raw.to_string();
                self.chem_num = false;
                self.chem_beat_at = 0.0;
                self.editor_focus = true;
                self.list_anim_at = 0.0;
            }
        }
    }
}

pub(crate) enum StudioOutcome {
    None,
    Close,
    Inline(String),
    Block(String),
    Chem(String),
}

struct Pal {
    card: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    a: Color32,
    a3: Color32,
    line: Color32,
    line_strong: Color32,
    pill: Color32,
    pill_line: Color32,
    hover_bg: Color32,
    table_head: Color32,
    err: Color32,
    warn: Color32,
    ok: Color32,
    chem_accent: Color32,
}

impl Pal {
    fn new(dark: bool) -> Self {
        let rgba = Color32::from_rgba_unmultiplied;
        if dark {
            Self {
                card: rgba(22, 28, 47, 255),
                ink: rgba(231, 235, 245, 255),
                ink_soft: rgba(170, 180, 204, 255),
                muted: rgba(107, 119, 150, 255),
                a: rgba(139, 147, 255, 255),
                a3: rgba(167, 139, 250, 255),
                line: rgba(255, 255, 255, 18),
                line_strong: rgba(255, 255, 255, 33),
                pill: rgba(255, 255, 255, 15),
                pill_line: rgba(255, 255, 255, 26),
                hover_bg: rgba(35, 43, 70, 255),
                table_head: rgba(255, 255, 255, 13),
                err: rgba(251, 113, 133, 255),
                warn: rgba(251, 191, 36, 255),
                ok: rgba(52, 211, 153, 255),
                chem_accent: rgba(94, 234, 212, 255),
            }
        } else {
            Self {
                card: rgba(255, 255, 255, 255),
                ink: rgba(27, 34, 51, 255),
                ink_soft: rgba(90, 100, 120, 255),
                muted: rgba(154, 163, 184, 255),
                a: rgba(99, 102, 241, 255),
                a3: rgba(139, 92, 246, 255),
                line: rgba(20, 30, 60, 18),
                line_strong: rgba(20, 30, 60, 31),
                pill: rgba(239, 242, 249, 255),
                pill_line: rgba(20, 30, 60, 23),
                hover_bg: rgba(255, 255, 255, 255),
                table_head: rgba(245, 247, 253, 255),
                err: rgba(225, 29, 72, 255),
                warn: rgba(180, 83, 9, 255),
                ok: rgba(15, 159, 110, 255),
                chem_accent: rgba(14, 159, 164, 255),
            }
        }
    }

    fn alpha(c: Color32, a: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
    }
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-bold".into()))
}

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn text_w(painter: &egui::Painter, text: &str, font: FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

/// 画一个可点击的文字/图标按钮，返回是否点击。
fn hit_button(
    ui: &mut egui::Ui,
    rect: Rect,
    painter: &egui::Painter,
    pal: &Pal,
    label: &str,
    hover: bool,
    primary: bool,
    disabled: bool,
    danger: bool,
) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(("fx_btn", label)), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.15);
    let r = if resp.hovered() && !disabled {
        rect.translate(Vec2::new(0.0, -1.0))
    } else {
        rect
    };
    if primary {
        let (c0, c1) = if disabled {
            (Pal::alpha(pal.a, 0.45), Pal::alpha(pal.a3, 0.45))
        } else {
            (pal.a, pal.a3)
        };
        if !disabled {
            paint_soft_shadow(
                painter,
                r,
                11,
                Pal::alpha(pal.a, 0.28 + 0.14 * t),
                5.0 + 2.0 * t,
                14.0,
            );
        }
        paint_gradient_rounded(painter, r, 11, c0, c1);
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            bold(12.5),
            Color32::WHITE,
        );
    } else if danger {
        let bg = if hover {
            Pal::alpha(pal.err, 0.14)
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(r, CornerRadius::same(11), bg);
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            bold(12.5),
            if hover { pal.err } else { pal.ink_soft },
        );
    } else {
        let bg = if hover {
            pal.hover_bg
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(r, CornerRadius::same(11), bg);
        if hover {
            painter.rect_stroke(
                r,
                CornerRadius::same(11),
                Stroke::new(1.0, pal.line),
                StrokeKind::Inside,
            );
        }
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            bold(11.5),
            if hover { pal.a } else { pal.ink_soft },
        );
    }
    if disabled {
        false
    } else {
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
}

fn draw_x_icon(p: &egui::Painter, c: Pos2, r: f32, col: Color32) {
    let s = Stroke::new(1.6, col);
    p.line_segment([c + Vec2::new(-r, -r), c + Vec2::new(r, r)], s);
    p.line_segment([c + Vec2::new(r, -r), c + Vec2::new(-r, r)], s);
}

fn draw_copy_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.4, col);
    p.rect_stroke(
        Rect::from_center_size(c + Vec2::new(-2.0, -2.0), Vec2::splat(9.0)),
        CornerRadius::same(2),
        s,
        StrokeKind::Middle,
    );
    p.rect_stroke(
        Rect::from_center_size(c + Vec2::new(2.0, 2.0), Vec2::splat(9.0)),
        CornerRadius::same(2),
        s,
        StrokeKind::Middle,
    );
}

fn draw_trash_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.4, col);
    p.line_segment([c + Vec2::new(-7.0, -5.0), c + Vec2::new(7.0, -5.0)], s);
    p.rect_stroke(
        Rect::from_center_size(c + Vec2::new(0.0, 2.0), Vec2::new(11.0, 11.0)),
        CornerRadius::same(2),
        s,
        StrokeKind::Middle,
    );
    p.line_segment([c + Vec2::new(-2.5, -8.0), c + Vec2::new(2.5, -8.0)], s);
}

fn draw_eye_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.4, col);
    p.circle_stroke(c, 5.0, s);
    p.circle_filled(c, 1.8, col);
}

fn draw_code_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.5, col);
    p.line_segment([c + Vec2::new(-2.0, -5.0), c + Vec2::new(-7.0, 0.0)], s);
    p.line_segment([c + Vec2::new(-7.0, 0.0), c + Vec2::new(-2.0, 5.0)], s);
    p.line_segment([c + Vec2::new(2.0, -5.0), c + Vec2::new(7.0, 0.0)], s);
    p.line_segment([c + Vec2::new(7.0, 0.0), c + Vec2::new(2.0, 5.0)], s);
}

fn draw_spark_icon(p: &egui::Painter, c: Pos2, r: f32, col: Color32) {
    let s = Stroke::new(1.4, col);
    p.line_segment([c + Vec2::new(-r, 0.0), c + Vec2::new(r, 0.0)], s);
    p.line_segment([c + Vec2::new(0.0, -r), c + Vec2::new(0.0, r)], s);
    p.line_segment(
        [
            c + Vec2::new(-r * 0.55, -r * 0.55),
            c + Vec2::new(r * 0.55, r * 0.55),
        ],
        s,
    );
    p.line_segment(
        [
            c + Vec2::new(-r * 0.55, r * 0.55),
            c + Vec2::new(r * 0.55, -r * 0.55),
        ],
        s,
    );
}

/// 烧瓶徽标（化学弹窗头部 / 工具按钮同源图形）。
fn draw_flask_icon(p: &egui::Painter, rect: Rect, col: Color32) {
    let c = rect.center();
    let s = rect.width() * 0.42;
    let stroke = Stroke::new(1.8, col);
    let pts = [
        c + Vec2::new(-s * 0.32, -s * 0.9),
        c + Vec2::new(s * 0.32, -s * 0.9),
        c + Vec2::new(s * 0.32, -s * 0.25),
        c + Vec2::new(s * 0.9, s * 0.75),
        c + Vec2::new(-s * 0.9, s * 0.75),
        c + Vec2::new(-s * 0.32, -s * 0.25),
    ];
    for w in pts.windows(2) {
        p.line_segment([w[0], w[1]], stroke);
    }
    p.line_segment([pts[5], pts[0]], stroke);
    p.line_segment(
        [
            c + Vec2::new(-s * 0.45, s * 0.25),
            c + Vec2::new(s * 0.45, s * 0.25),
        ],
        Stroke::new(1.4, col),
    );
}

fn draw_badge(p: &egui::Painter, _pal: &Pal, kind: StudioKind, x: f32, y: f32) {
    let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(46.0));
    if kind.is_chem() {
        let c0 = Color32::from_rgb(0x2d, 0xd4, 0xbf);
        let c1 = Color32::from_rgb(0x5b, 0x8d, 0xef);
        let c2 = Color32::from_rgb(0x8b, 0x5c, 0xf6);
        paint_soft_shadow(p, rect, 15, Pal::alpha(c0, 0.40), 8.0, 18.0);
        paint_gradient3_rounded(p, rect, 15, c0, c1, c2);
    } else {
        let c0 = Color32::from_rgb(99, 102, 241);
        let c1 = Color32::from_rgb(167, 139, 250);
        paint_soft_shadow(p, rect, 15, Pal::alpha(c0, 0.38), 8.0, 18.0);
        paint_gradient_rounded(p, rect, 15, c0, c1);
    }
    p.rect_stroke(
        rect.shrink(3.0),
        CornerRadius::same(13),
        Stroke::new(1.0, Color32::from_white_alpha(52)),
        StrokeKind::Inside,
    );
    match kind {
        StudioKind::Inline => {
            p.text(
                rect.center() + Vec2::new(0.0, 1.0),
                Align2::CENTER_CENTER,
                "x²",
                bold(20.0),
                Color32::WHITE,
            );
        }
        StudioKind::Block => {
            p.text(
                rect.center() + Vec2::new(0.0, 0.0),
                Align2::CENTER_CENTER,
                "∑",
                bold(22.0),
                Color32::WHITE,
            );
        }
        StudioKind::Chem => draw_flask_icon(p, rect.shrink(8.0), Color32::WHITE),
    }
}

fn pill_tag(
    p: &egui::Painter,
    x: f32,
    cy: f32,
    label: &str,
    pal: &Pal,
    bg: Color32,
    fg: Color32,
    h: f32,
    font: FontId,
) -> f32 {
    let tw = text_w(p, label, font.clone());
    let r = Rect::from_min_size(Pos2::new(x, cy - h * 0.5), Vec2::new(tw + 16.0, h));
    p.rect_filled(r, CornerRadius::same((h * 0.45) as u8), bg);
    p.rect_stroke(
        r,
        CornerRadius::same((h * 0.45) as u8),
        Stroke::new(1.0, pal.pill_line),
        StrokeKind::Inside,
    );
    p.text(r.center(), Align2::CENTER_CENTER, label, font, fg);
    r.width()
}

fn draw_editor_icon_btn(p: &egui::Painter, rect: Rect, hover: bool, pal: &Pal, danger: bool) {
    let bg = if hover {
        if danger {
            Pal::alpha(pal.err, 0.14)
        } else {
            pal.hover_bg
        }
    } else {
        Color32::TRANSPARENT
    };
    p.rect_filled(rect, CornerRadius::same(11), bg);
    if hover {
        p.rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(
                1.0,
                if danger {
                    Pal::alpha(pal.err, 0.35)
                } else {
                    pal.line_strong
                },
            ),
            StrokeKind::Inside,
        );
    }
}

/// 弹窗入口：返回插入/关闭结果。
pub(crate) fn show(
    ctx: &egui::Context,
    state: &mut FormulaStudio,
    theme: &Theme,
    cache: &mut FormulaCache,
    ghost: &mut Option<FormulaGhost>,
) -> StudioOutcome {
    let Some(kind) = state.kind else {
        return StudioOutcome::None;
    };
    // 公式编辑框里有幽灵续写时，Esc 先取消幽灵，不关闭整个弹窗。
    if ghost.as_ref().is_some_and(|g| {
        !g.text.is_empty()
            && Some(g.kind) == formula_completion_kind(kind)
            && g.edit_target == state.edit_target
    }) && ctx.input(|i| i.key_pressed(egui::Key::Escape))
    {
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    }
                )
            });
        });
        *ghost = None;
        ctx.request_repaint();
    }
    let now = ctx.input(|i| i.time);
    if state.opened_at <= 0.0 {
        state.opened_at = now;
    }
    let elapsed = (now - state.opened_at) as f32;
    let anim = ease_out((elapsed / 0.40).clamp(0.0, 1.0));
    if anim < 1.0 {
        ctx.request_repaint();
    }
    let dark = theme.kind.is_dark();
    let pal = Pal::new(dark);
    let screen = ctx
        .input(|i| i.raw.screen_rect)
        .unwrap_or_else(|| ctx.content_rect());
    let mut outcome = StudioOutcome::None;

    // 遮罩：径向紫 / 深色 + 模糊感，点遮罩关闭。
    let mask_rect = screen;
    // 遮罩和卡片都是可交互的 Foreground Area。点击遮罩关闭时 egui 会把遮罩
    // 记为「置顶」，而同层级 Area 的先后顺序会跨帧保留，导致第二次打开时
    // 遮罩压在卡片上面、整张弹窗蒙上一层灰。每帧显式把卡片设为遮罩的
    // sublayer，保证帧末排序固定为「遮罩在下、卡片在上」。
    let mask_layer = egui::LayerId::new(Order::Foreground, egui::Id::unique("fx_studio_mask"));
    let card_layer = egui::LayerId::new(Order::Foreground, egui::Id::unique("fx_studio_card"));
    ctx.set_sublayer(mask_layer, card_layer);
    egui::Area::new(egui::Id::unique("fx_studio_mask"))
        .order(Order::Foreground)
        .fixed_pos(mask_rect.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(mask_rect.size(), Sense::click());
            let p = ui.painter();
            if dark {
                p.rect_filled(
                    r,
                    0.0,
                    Color32::from_rgba_unmultiplied(4, 6, 18, (205.0 * anim) as u8),
                );
                p.circle_filled(
                    r.center(),
                    r.width() * 0.42,
                    Color32::from_rgba_unmultiplied(99, 102, 241, (30.0 * anim) as u8),
                );
                p.circle_filled(
                    r.center() + Vec2::new(r.width() * 0.18, -r.height() * 0.1),
                    r.width() * 0.24,
                    Color32::from_rgba_unmultiplied(139, 92, 246, (22.0 * anim) as u8),
                );
            } else {
                p.rect_filled(
                    r,
                    0.0,
                    Color32::from_rgba_unmultiplied(15, 23, 42, (92.0 * anim) as u8),
                );
                p.circle_filled(
                    r.center(),
                    r.width() * 0.42,
                    Color32::from_rgba_unmultiplied(99, 102, 241, (26.0 * anim) as u8),
                );
                p.circle_filled(
                    r.center() + Vec2::new(r.width() * 0.18, -r.height() * 0.1),
                    r.width() * 0.24,
                    Color32::from_rgba_unmultiplied(139, 92, 246, (18.0 * anim) as u8),
                );
            }
            if resp.clicked() {
                outcome = StudioOutcome::Close;
            }
        });
    if matches!(outcome, StudioOutcome::Close) {
        return outcome;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return StudioOutcome::Close;
    }

    let (card_w, card_h) = match kind {
        StudioKind::Inline => (
            (screen.width() - 32.0).clamp(360.0, 660.0),
            500.0_f32.min(screen.height() - 32.0),
        ),
        StudioKind::Block => (
            (screen.width() - 40.0).clamp(680.0, 1100.0),
            (screen.height() - 48.0).clamp(520.0, 790.0),
        ),
        StudioKind::Chem => (
            (screen.width() - 40.0).clamp(680.0, 1100.0),
            (screen.height() - 48.0).clamp(500.0, 748.0),
        ),
    };
    let y_off = (1.0 - anim) * 18.0;
    let card_pos = screen.center() + Vec2::new(0.0, y_off);

    egui::Area::new(egui::Id::unique("fx_studio_card"))
        .order(Order::Foreground)
        .fixed_pos(card_pos)
        .pivot(Align2::CENTER_CENTER)
        .show(ctx, |ui| {
            ui.set_opacity(0.25 + 0.75 * anim);
            // 与其他弹窗保持同一档柔和阴影：此前的 blur 90 + offset 34 +
            // 偏蓝紫的高不透明度在浅色遮罩上会拖出一大块紫色光晕。
            let shadow = egui::epaint::Shadow {
                offset: [0, 22],
                blur: 44,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 140)
                } else {
                    Color32::from_rgba_unmultiplied(15, 23, 42, 56)
                },
            };
            let frame = egui::Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(1.0, pal.line_strong))
                .corner_radius(24.0)
                .inner_margin(Margin::same(0))
                .shadow(shadow);
            frame.show(ui, |ui| {
                let (card, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
                let p = ui.painter().clone();
                // 顶部渐变细线与环境光斑
                let top_line = Rect::from_min_size(
                    card.min + Vec2::new(card_w * 0.12, 0.5),
                    Vec2::new(card_w * 0.76, 1.5),
                );
                paint_gradient_rounded(
                    &p,
                    top_line,
                    1,
                    Pal::alpha(pal.a, 0.75),
                    Pal::alpha(pal.a3, 0.0),
                );
                let glow_col = if kind.is_chem() {
                    pal.chem_accent
                } else {
                    pal.a
                };
                p.circle_filled(
                    card.min + Vec2::new(card_w * 0.12, 10.0),
                    150.0,
                    Pal::alpha(glow_col, if dark { 0.07 } else { 0.045 }),
                );
                p.circle_filled(
                    card.min + Vec2::new(card_w * 0.88, 30.0),
                    130.0,
                    Pal::alpha(pal.a3, if dark { 0.06 } else { 0.04 }),
                );

                match kind {
                    StudioKind::Inline => {
                        show_inline_header(&p, card, card_w, &pal, ui);
                        outcome = show_inline_body(ui, ctx, state, card, &pal, cache, dark);
                    }
                    StudioKind::Block | StudioKind::Chem => {
                        outcome = show_block_like(
                            ui, ctx, state, kind, card, &pal, cache, dark, theme, elapsed, ghost,
                        );
                    }
                }
            });
        });
    outcome
}

fn show_inline_header(p: &egui::Painter, card: Rect, _w: f32, pal: &Pal, ui: &mut egui::Ui) {
    draw_badge(
        p,
        pal,
        StudioKind::Inline,
        card.left() + 24.0,
        card.top() + 20.0,
    );
    let x = card.left() + 84.0;
    p.circle_filled(Pos2::new(x + 3.0, card.top() + 26.0), 2.6, pal.a);
    p.text(
        Pos2::new(x + 12.0, card.top() + 26.0),
        Align2::LEFT_CENTER,
        "INLINE FORMULA",
        bold(10.0),
        pal.a,
    );
    let title_y = card.top() + 46.0;
    p.text(
        Pos2::new(x, title_y),
        Align2::LEFT_CENTER,
        "行内公式",
        bold(18.0),
        pal.ink,
    );
    let tw = text_w(p, "行内公式", bold(18.0));
    pill_tag(
        p,
        x + tw + 10.0,
        title_y,
        "$...$",
        pal,
        Pal::alpha(pal.a, 0.10),
        pal.a,
        22.0,
        mono(11.0),
    );
    p.text(
        Pos2::new(x, card.top() + 70.0),
        Align2::LEFT_CENTER,
        "输入 LaTeX，公式会自然嵌入正文行内，与前后文字保持同一基线。",
        FontId::proportional(11.5),
        pal.muted,
    );
    let close = Rect::from_min_size(
        Pos2::new(card.right() - 24.0 - 34.0, card.top() + 22.0),
        Vec2::splat(34.0),
    );
    let resp = ui.interact(close, ui.scope_id().with("fx_inline_close"), Sense::click());
    draw_editor_icon_btn(p, close, resp.hovered(), pal, true);
    draw_x_icon(
        p,
        close.center(),
        6.0,
        if resp.hovered() { pal.err } else { pal.muted },
    );
}

fn show_inline_body(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut FormulaStudio,
    card: Rect,
    pal: &Pal,
    cache: &mut FormulaCache,
    _dark: bool,
) -> StudioOutcome {
    let mut outcome = StudioOutcome::None;
    let w = card.width();
    let left = card.left() + 24.0;
    let cw = w - 48.0;
    let p = ui.painter().clone();

    // 标题行
    let y = card.top() + 104.0;
    p.text(
        Pos2::new(left, y),
        Align2::LEFT_CENTER,
        "公式内容（LaTeX）",
        bold(11.5),
        pal.ink_soft,
    );
    p.text(
        Pos2::new(card.right() - 24.0, y),
        Align2::RIGHT_CENTER,
        "无需输入两侧的 $ 符号",
        FontId::proportional(10.5),
        pal.muted,
    );

    // 输入框
    let input = Rect::from_min_size(Pos2::new(left, y + 14.0), Vec2::new(cw, 48.0));
    p.rect_filled(input, CornerRadius::same(14), pal.pill);
    p.rect_stroke(
        input,
        CornerRadius::same(14),
        Stroke::new(1.0, pal.line_strong),
        StrokeKind::Inside,
    );
    p.text(
        Pos2::new(input.left() + 16.0, input.center().y),
        Align2::LEFT_CENTER,
        "$",
        mono(17.0),
        pal.a,
    );
    p.text(
        Pos2::new(input.right() - 16.0, input.center().y),
        Align2::RIGHT_CENTER,
        "$",
        mono(17.0),
        pal.a,
    );
    let edit_rect = input.shrink2(Vec2::new(38.0, 6.0));
    let edit_id = egui::Id::unique("fx_inline_edit");
    let mut edit_resp = None;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(edit_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_clip_rect(edit_rect);
            let out = egui::TextEdit::singleline(&mut state.inline_tex)
                .id(edit_id)
                .frame(egui::Frame::NONE)
                .desired_width(edit_rect.width())
                .font(mono(14.5))
                .text_color(pal.ink)
                .hint_text(egui::RichText::new("例如 E = mc^2").color(pal.muted))
                .show(ui);
            if state.inline_focus {
                out.response.request_focus();
                if out.response.has_focus() {
                    state.inline_focus = false;
                    if state.inline_select_all {
                        state.inline_select_all = false;
                        let len = state.inline_tex.chars().count();
                        if let Some(mut ts) = egui::TextEdit::load_state(ctx, edit_id) {
                            ts.cursor.set_char_range(Some(CCursorRange::two(
                                CCursor::new(0),
                                CCursor::new(len),
                            )));
                            ts.store(ctx, edit_id);
                        }
                    }
                }
            }
            edit_resp = Some(out.response.clone());
        },
    );
    let enter_pressed = edit_resp
        .as_ref()
        .is_some_and(|r| r.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)))
        || (edit_resp.as_ref().is_some_and(|r| r.has_focus())
            && ctx.input(|i| i.key_pressed(egui::Key::Enter)));

    // 快捷模板 chips
    let chips_y = input.bottom() + 14.0;
    let chip_gap = 6.0;
    let chip_w = (cw - chip_gap * 5.0) / 6.0;
    for (i, tpl) in INLINE_TEMPLATES.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(left + i as f32 * (chip_w + chip_gap), chips_y),
            Vec2::new(chip_w, 27.0),
        );
        let active = state.inline_tex.trim() == tpl.tex;
        let resp = ui.interact(r, ui.scope_id().with(("fx_inline_chip", i)), Sense::click());
        let ht = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.14);
        let bg = if active {
            Pal::alpha(pal.a, 0.12)
        } else {
            lerp_color(pal.pill, pal.hover_bg, ht)
        };
        p.rect_filled(r, CornerRadius::same(8), bg);
        p.rect_stroke(
            r,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if active {
                    Pal::alpha(pal.a, 0.55)
                } else {
                    pal.pill_line
                },
            ),
            StrokeKind::Inside,
        );
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            tpl.name,
            FontId::proportional(11.5),
            if active { pal.a } else { pal.ink_soft },
        );
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            state.inline_tex = tpl.tex.to_string();
            state.inline_focus = true;
        }
    }

    // 预览卡
    let pv = Rect::from_min_size(Pos2::new(left, chips_y + 27.0 + 14.0), Vec2::new(cw, 158.0));
    p.rect_filled(pv, CornerRadius::same(16), pal.table_head);
    p.rect_stroke(
        pv,
        CornerRadius::same(16),
        Stroke::new(1.0, pal.line),
        StrokeKind::Inside,
    );
    draw_eye_icon(&p, Pos2::new(pv.left() + 20.0, pv.top() + 20.0), pal.muted);
    p.text(
        Pos2::new(pv.left() + 34.0, pv.top() + 20.0),
        Align2::LEFT_CENTER,
        "行内效果预览",
        bold(11.0),
        pal.ink_soft,
    );
    let in_w = 52.0;
    let in_r = Rect::from_min_size(
        Pos2::new(pv.right() - 16.0 - in_w, pv.top() + 9.0),
        Vec2::new(in_w, 22.0),
    );
    p.rect_filled(in_r, CornerRadius::same(11), pal.pill);
    p.rect_stroke(
        in_r,
        CornerRadius::same(11),
        Stroke::new(1.0, pal.pill_line),
        StrokeKind::Inside,
    );
    p.text(
        in_r.center(),
        Align2::CENTER_CENTER,
        "INLINE",
        bold(9.5),
        pal.a,
    );

    let tex = state.inline_tex.trim();
    let check = validate_tex(tex);
    let mid_y = pv.top() + 78.0;
    if !tex.is_empty() {
        if let Some(r) = cache.shapes(tex, 22.0, MathDisplay::Inline) {
            let max_w = (pv.width() - 80.0).max(80.0);
            let scale = (max_w / r.size.x.max(1.0)).min(1.0);
            let size = r.size * scale;
            let origin = Pos2::new(pv.center().x - size.x * 0.5, mid_y - size.y * 0.5);
            for shape in transform_shapes(&r.shapes, origin, scale, pal.ink, ctx.pixels_per_point())
            {
                p.add(shape);
            }
        }
    }
    let line_y = pv.bottom() - 26.0;
    let font = FontId::proportional(11.5);
    let before = "在正文中，";
    let after = "会与前后文字自然排在同一行。";
    let bw = text_w(&p, before, font.clone());
    let aw = text_w(&p, after, font.clone());
    let fw = 96.0;
    let total = bw + fw + aw + 12.0;
    let mut cx = pv.center().x - total * 0.5;
    p.text(
        Pos2::new(cx, line_y),
        Align2::LEFT_CENTER,
        before,
        font.clone(),
        pal.muted,
    );
    cx += bw + 6.0;
    let chip = Rect::from_min_size(Pos2::new(cx, line_y - 11.0), Vec2::new(fw, 22.0));
    p.rect_filled(chip, CornerRadius::same(7), pal.pill);
    p.rect_stroke(
        chip,
        CornerRadius::same(7),
        Stroke::new(1.0, pal.pill_line),
        StrokeKind::Inside,
    );
    p.text(
        chip.center(),
        Align2::CENTER_CENTER,
        if tex.is_empty() { "—" } else { "公式" },
        FontId::proportional(10.5),
        pal.ink_soft,
    );
    cx += fw + 6.0;
    p.text(
        Pos2::new(cx, line_y),
        Align2::LEFT_CENTER,
        after,
        font,
        pal.muted,
    );

    // 提示行
    let hint_y = pv.bottom() + 22.0;
    let hint = if tex.is_empty() {
        "试试下方的快捷模板，或输入自己的 LaTeX"
    } else if !check.ok {
        "公式存在语法问题，请检查花括号或环境标记"
    } else {
        "在正文中保持行内大小，不打断段落节奏"
    };
    p.text(
        Pos2::new(left, hint_y),
        Align2::LEFT_CENTER,
        hint,
        FontId::proportional(11.0),
        if !check.ok && !check.empty {
            pal.err
        } else {
            pal.muted
        },
    );
    p.text(
        Pos2::new(card.right() - 24.0, hint_y),
        Align2::RIGHT_CENTER,
        format!("{} 字符", tex.chars().count()),
        FontId::proportional(10.5),
        pal.muted,
    );

    // 底部操作条
    let foot = Rect::from_min_size(
        Pos2::new(card.left(), card.bottom() - 58.0),
        Vec2::new(w, 58.0),
    );
    p.line_segment(
        [foot.left_top(), foot.right_top()],
        Stroke::new(1.0, pal.line),
    );
    let can = check.ok && !tex.is_empty();
    let insert_r = Rect::from_min_size(
        Pos2::new(card.right() - 24.0 - 96.0, foot.center().y - 18.0),
        Vec2::new(96.0, 36.0),
    );
    let cancel_r = Rect::from_min_size(
        Pos2::new(insert_r.left() - 10.0 - 62.0, foot.center().y - 18.0),
        Vec2::new(62.0, 36.0),
    );
    if hit_button(ui, cancel_r, &p, pal, "取消", false, false, false, false) {
        return StudioOutcome::Close;
    }
    if hit_button(ui, insert_r, &p, pal, "插入公式", false, true, !can, false)
        || (enter_pressed && can)
    {
        if can {
            outcome = StudioOutcome::Inline(tex.to_string());
        }
    }
    // 关闭按钮
    let close = Rect::from_min_size(
        Pos2::new(card.right() - 24.0 - 34.0, card.top() + 22.0),
        Vec2::splat(34.0),
    );
    if ui
        .interact(
            close,
            ui.scope_id().with("fx_inline_close2"),
            Sense::click(),
        )
        .clicked()
    {
        return StudioOutcome::Close;
    }
    outcome
}

fn show_block_like(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut FormulaStudio,
    kind: StudioKind,
    card: Rect,
    pal: &Pal,
    cache: &mut FormulaCache,
    dark: bool,
    theme: &Theme,
    elapsed: f32,
    ghost: &mut Option<FormulaGhost>,
) -> StudioOutcome {
    let mut outcome = StudioOutcome::None;
    let w = card.width();
    let chem = kind.is_chem();
    let p = ui.painter().clone();

    // ---------------- 头部 ----------------
    draw_badge(&p, pal, kind, card.left() + 24.0, card.top() + 18.0);
    let hx = card.left() + 84.0;
    let accent = if chem { pal.chem_accent } else { pal.a };
    p.circle_filled(Pos2::new(hx + 3.0, card.top() + 24.0), 2.6, accent);
    p.text(
        Pos2::new(hx + 12.0, card.top() + 24.0),
        Align2::LEFT_CENTER,
        if chem {
            "CHEMISTRY REACTION STUDIO"
        } else {
            "BLOCK FORMULA STUDIO"
        },
        bold(10.0),
        accent,
    );
    let title_y = card.top() + 44.0;
    let title = if chem {
        if state.edit_target.is_some() {
            "编辑化学公式"
        } else {
            "化学公式"
        }
    } else if state.edit_target.is_some() {
        "编辑数学公式"
    } else {
        "数学公式"
    };
    let tag_label = if chem { "\\ce{...}" } else { "$$...$$" };
    p.text(
        Pos2::new(hx, title_y),
        Align2::LEFT_CENTER,
        title,
        bold(18.0),
        pal.ink,
    );
    let tw = text_w(&p, title, bold(18.0));
    pill_tag(
        &p,
        hx + tw + 10.0,
        title_y,
        tag_label,
        pal,
        Pal::alpha(accent, 0.09),
        accent,
        22.0,
        mono(11.0),
    );
    // 化学弹窗去掉多余的说明小字：左侧编辑区、右侧预览区标题已经足够直观，
    // 省下的纵向空间让下方走分类、模板和编辑区更紧凑。
    if !chem {
        let desc = format!(
            "左侧书写 TeX，右侧实时预览；按 6 个学段精选 {TOTAL_FORMULA_TEMPLATES} 个常用公式，也可以自由编辑。"
        );
        p.text(
            Pos2::new(hx, card.top() + 67.0),
            Align2::LEFT_CENTER,
            desc,
            FontId::proportional(11.5),
            pal.muted,
        );
    }

    // 右上工具按钮：复制 / 复制 Markdown / 清空 / 关闭
    let copy_label = if chem { "复制 \\ce" } else { "复制 LaTeX" };
    let labels: [&str; 3] = [copy_label, "复制 Markdown", "清空"];
    let mut rx = card.right() - 24.0;
    let close_r = Rect::from_min_size(Pos2::new(rx - 34.0, card.top() + 22.0), Vec2::splat(34.0));
    let close_resp = ui.interact(close_r, ui.scope_id().with("fx_close"), Sense::click());
    draw_editor_icon_btn(&p, close_r, close_resp.hovered(), pal, true);
    draw_x_icon(
        &p,
        close_r.center(),
        6.0,
        if close_resp.hovered() {
            pal.err
        } else {
            pal.muted
        },
    );
    if close_resp
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        return StudioOutcome::Close;
    }
    rx = close_r.left() - 8.0;
    for (i, label) in labels.iter().enumerate().rev() {
        let bw = text_w(&p, label, bold(11.5)) + 34.0;
        let r = Rect::from_min_size(Pos2::new(rx - bw, card.top() + 23.0), Vec2::new(bw, 32.0));
        let resp = ui.interact(r, ui.scope_id().with(("fx_head_btn", i)), Sense::click());
        let ht = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.14);
        let is_copy = i < 2;
        let copied_ok = state
            .copied
            .is_some_and(|(l, until)| l == *label && now_secs(ctx) < until);
        // 悬停上浮 1px（参考页 `.fx-icon-btn:hover{transform:translateY(-1px)}`）。
        let draw_r = if ht > 0.0 && !copied_ok {
            r.translate(Vec2::new(0.0, -ht))
        } else {
            r
        };
        let bg = if copied_ok {
            Pal::alpha(pal.ok, 0.16)
        } else if ht > 0.0 {
            lerp_color(
                if chem {
                    Pal::alpha(pal.hover_bg, if dark { 0.55 } else { 0.86 })
                } else {
                    Color32::TRANSPARENT
                },
                pal.hover_bg,
                ht,
            )
        } else if chem {
            // 参考页 `.fx-icon-btn` 静止态：hover-bg 86% + line-strong 描边。
            Pal::alpha(pal.hover_bg, if dark { 0.55 } else { 0.86 })
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(draw_r, CornerRadius::same(10), bg);
        if ht > 0.0 || copied_ok || chem {
            p.rect_stroke(
                draw_r,
                CornerRadius::same(10),
                Stroke::new(
                    1.0,
                    if copied_ok {
                        Pal::alpha(pal.ok, 0.35)
                    } else if chem && ht > 0.0 {
                        Pal::alpha(accent, 0.38)
                    } else if chem {
                        pal.line_strong
                    } else {
                        pal.line
                    },
                ),
                StrokeKind::Inside,
            );
        }
        let fg = if copied_ok {
            pal.ok
        } else if ht > 0.0 {
            accent
        } else {
            pal.ink_soft
        };
        let icon_x = draw_r.left() + 14.0;
        if is_copy {
            if copied_ok {
                let s = Stroke::new(1.6, pal.ok);
                p.line_segment(
                    [
                        Pos2::new(icon_x - 4.0, draw_r.center().y),
                        Pos2::new(icon_x - 1.0, draw_r.center().y + 3.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        Pos2::new(icon_x - 1.0, draw_r.center().y + 3.0),
                        Pos2::new(icon_x + 4.0, draw_r.center().y - 3.0),
                    ],
                    s,
                );
            } else {
                draw_copy_icon(&p, Pos2::new(icon_x, draw_r.center().y), fg);
            }
        } else {
            draw_trash_icon(&p, Pos2::new(icon_x, draw_r.center().y), fg);
        }
        let show = if copied_ok {
            if *label == "复制 Markdown" {
                "已复制"
            } else {
                "已复制"
            }
        } else {
            label
        };
        p.text(
            Pos2::new(draw_r.left() + 26.0, draw_r.center().y),
            Align2::LEFT_CENTER,
            show,
            bold(11.5),
            fg,
        );
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            match i {
                0 => {
                    let txt = if chem {
                        chem_source_ce(&state.chem_tex)
                    } else {
                        state.block_tex.trim().to_string()
                    };
                    if !txt.is_empty() {
                        ctx.copy_text(txt);
                        state.copied = Some((copy_label, now_secs(ctx) + 1.3));
                    }
                }
                1 => {
                    let tag_num = {
                        let t = state.tag_text.trim();
                        if t.is_empty() { "1" } else { t }
                    };
                    let txt = if chem {
                        let tag = state.chem_num.then_some(tag_num);
                        crate::render::chem_markdown_block(&state.chem_tex, tag)
                    } else {
                        let tag = state.block_num.then_some(tag_num);
                        formula_markdown_block(&state.block_tex, tag)
                    };
                    if !txt.is_empty() {
                        ctx.copy_text(txt);
                        state.copied = Some(("复制 Markdown", now_secs(ctx) + 1.3));
                    }
                }
                _ => {
                    if chem {
                        state.chem_tex.clear();
                    } else {
                        state.block_tex.clear();
                    }
                    state.block_num = false;
                    state.chem_num = false;
                    if chem {
                        state.chem_cat = ChemCategory::Junior;
                    } else {
                        state.topic = None;
                    }
                    state.editor_focus = true;
                }
            }
        }
        rx = r.left() - 6.0;
    }

    // ---------------- 学段条 / 分类条 / 模板条 ----------------
    // 化学弹窗没有描述文案，分类条上移 16px，收掉标题下方的空白。
    let mut y = card.top() + if chem { 68.0 } else { 84.0 };
    let mut new_stage: Option<FormulaStage> = None;
    let mut new_topic: Option<Option<String>> = None;
    let ed_w = w - 44.0;

    if !chem {
        let label_font = FontId::proportional(10.5);
        p.text(
            Pos2::new(card.left() + 22.0, y + 17.0),
            Align2::LEFT_CENTER,
            "学段",
            label_font,
            pal.muted,
        );
        let tiers_x = card.left() + 58.0;
        let gap = 5.0;
        // 每个学段盒按「徽标 + 名称 + 数量胶囊」的实际宽度收紧，
        // 不再把整行剩余宽度平均摊给 6 个学段，避免盒子被拉得过宽、内容之间空出一大截。
        let tw = FormulaStage::ALL
            .iter()
            .map(|stage| {
                let label_w = text_w(&p, stage.label(), bold(11.0));
                let cnt = common_formulas(*stage).len().to_string();
                let cnt_w = text_w(&p, &cnt, bold(9.0)) + 10.0;
                // 左内边距 7.5 + 徽标 21 + 间距 5 + 名称 + 间距 10 + 数量胶囊 + 右内边距 6
                7.5 + 21.0 + 5.0 + label_w + 10.0 + cnt_w + 6.0
            })
            .fold(96.0_f32, f32::max);
        let tiers_w = tw * 6.0 + gap * 5.0;
        let tier_rect = Rect::from_min_size(Pos2::new(tiers_x, y), Vec2::new(tiers_w, 30.0));
        paint_vertical_gradient_rounded(
            &p,
            tier_rect,
            15,
            Pal::alpha(accent, if dark { 0.07 } else { 0.055 }),
            Pal::alpha(accent, if dark { 0.035 } else { 0.025 }),
        );
        p.rect_stroke(
            tier_rect,
            CornerRadius::same(15),
            Stroke::new(1.0, pal.line),
            StrokeKind::Inside,
        );
        for (i, stage) in FormulaStage::ALL.iter().enumerate() {
            let r = Rect::from_min_size(
                Pos2::new(tiers_x + i as f32 * (tw + gap), y),
                Vec2::new(tw, 30.0),
            );
            let active = state.stage == *stage;
            let resp = ui.interact(r, ui.scope_id().with(("fx_tier", i)), Sense::click());
            let ht = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.15);
            if active {
                paint_gradient_rounded(&p, r.shrink(1.0), 14, pal.a, pal.a3);
            } else if ht > 0.0 {
                p.rect_filled(
                    r.shrink(1.0),
                    CornerRadius::same(14),
                    Pal::alpha(accent, 0.08 * ht),
                );
            }
            let fg = if active {
                Color32::WHITE
            } else {
                lerp_color(pal.ink_soft, pal.ink, ht)
            };
            let badge =
                Rect::from_center_size(Pos2::new(r.left() + 18.0, r.center().y), Vec2::splat(21.0));
            p.rect_filled(
                badge,
                CornerRadius::same(7),
                if active {
                    Color32::from_white_alpha(44)
                } else {
                    Pal::alpha(accent, 0.12)
                },
            );
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                stage.badge(),
                bold(10.0),
                if active { Color32::WHITE } else { accent },
            );
            p.text(
                Pos2::new(badge.right() + 5.0, r.center().y),
                Align2::LEFT_CENTER,
                stage.label(),
                bold(11.0),
                fg,
            );
            let cnt = common_formulas(*stage).len().to_string();
            let cw2 = text_w(&p, &cnt, bold(9.0)) + 10.0;
            let cr = Rect::from_min_size(
                Pos2::new(r.right() - 6.0 - cw2, r.center().y - 8.0),
                Vec2::new(cw2, 16.0),
            );
            p.rect_filled(
                cr,
                CornerRadius::same(8),
                if active {
                    Color32::from_white_alpha(44)
                } else {
                    Pal::alpha(accent, 0.10)
                },
            );
            p.text(
                cr.center(),
                Align2::CENTER_CENTER,
                cnt,
                bold(9.0),
                if active { Color32::WHITE } else { pal.muted },
            );
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
                new_stage = Some(*stage);
            }
        }
        y += 34.0;
    }
    if let Some(st) = new_stage {
        state.stage = st;
        state.topic = None;
        let first = common_formulas(st)[0];
        state.block_tex = first.tex.to_string();
        state.block_num = false;
        state.list_anim_at = now_secs(ctx);
        state.editor_focus = true;
    }

    // 分类条：参考页 `.fx-cats` 是 pill 85% 底 + pill-line 描边的圆角分组容器
    // （padding 3px、圆角 12px），里面再放 27px 高的 `.fx-cat` 胶囊。
    let ribbon_h = 30.0;
    let short_w = 190.0;
    p.text(
        Pos2::new(card.left() + 22.0, y + ribbon_h * 0.5),
        Align2::LEFT_CENTER,
        "分类",
        FontId::proportional(10.5),
        pal.muted,
    );
    let rib_x = card.left() + 58.0;
    let rib_w = ed_w - 36.0 - short_w;
    let cat_labels: Vec<String> = if chem {
        ChemCategory::ALL
            .iter()
            .map(|cat| format!("{} {}", cat.label(), chem_templates(*cat).len()))
            .collect()
    } else {
        let mut v = vec![format!("全部 {}", common_formulas(state.stage).len())];
        for tp in state.stage.topics() {
            let cnt = formula_count(state.stage, Some(tp));
            if cnt > 0 {
                v.push(format!("{tp} {cnt}"));
            }
        }
        v
    };
    let group_w: f32 = cat_labels.iter().map(|l| ribbon_pill_w(&p, l)).sum::<f32>()
        + 5.0 * cat_labels.len().saturating_sub(1) as f32
        + 8.0;
    let group_rect =
        Rect::from_min_size(Pos2::new(rib_x, y), Vec2::new(group_w.min(rib_w), ribbon_h));
    p.rect_filled(
        group_rect,
        CornerRadius::same(12),
        Pal::alpha(pal.pill, 0.85),
    );
    p.rect_stroke(
        group_rect,
        CornerRadius::same(12),
        Stroke::new(1.0, pal.pill_line),
        StrokeKind::Inside,
    );
    let rib_rect = Rect::from_min_size(
        Pos2::new(rib_x + 4.0, y + 2.5),
        Vec2::new((group_w - 8.0).min(rib_w - 4.0).max(20.0), 25.0),
    );
    scroll_strip(
        ui,
        rib_rect,
        25.0,
        egui::Id::unique(if chem { "fx_chem_ribbon" } else { "fx_ribbon" }),
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if chem {
                    for (i, cat) in ChemCategory::ALL.iter().enumerate() {
                        let active = state.chem_cat == *cat;
                        let cnt = chem_templates(*cat).len();
                        if ribbon_pill(
                            ui,
                            ctx,
                            &p,
                            pal,
                            accent,
                            &format!("{} {cnt}", cat.label()),
                            active,
                        ) {
                            state.chem_cat = *cat;
                            let first = chem_templates(*cat)[0];
                            state.chem_tex = first.raw.to_string();
                            state.chem_num = false;
                            state.list_anim_at = now_secs(ctx);
                            state.chem_beat_at = now_secs(ctx);
                            state.editor_focus = true;
                        }
                        let _ = i;
                    }
                } else {
                    let total = common_formulas(state.stage).len();
                    if ribbon_pill(
                        ui,
                        ctx,
                        &p,
                        pal,
                        accent,
                        &format!("全部 {total}"),
                        state.topic.is_none(),
                    ) {
                        new_topic = Some(None);
                    }
                    for tp in state.stage.topics() {
                        let cnt = formula_count(state.stage, Some(tp));
                        if cnt == 0 {
                            continue;
                        }
                        let active = state.topic.as_deref() == Some(*tp);
                        if ribbon_pill(ui, ctx, &p, pal, accent, &format!("{tp} {cnt}"), active) {
                            new_topic = Some(Some((*tp).to_string()));
                        }
                    }
                }
            });
        },
    );
    if let Some(tp) = new_topic {
        state.topic = tp.clone();
        let list = crate::render::templates_in_topic(state.stage, state.topic.as_deref());
        if let Some(first) = list.first() {
            state.block_tex = first.tex.to_string();
            state.block_num = false;
        }
        state.list_anim_at = now_secs(ctx);
        state.editor_focus = true;
    }
    // 快捷键提示（参考页 `.fx-ribbon-meta`：说明文字 + 3 枚键帽 kbd，右对齐）
    let kbd_font = mono(9.5);
    let keys: &[&str] = if cfg!(target_os = "macos") {
        &["Ctrl", "⌘", "Enter"]
    } else {
        &["Ctrl", "Enter"]
    };
    let meta_label = "快捷插入";
    let label_w = text_w(&p, meta_label, FontId::proportional(10.5));
    let sep_w = text_w(&p, "/", FontId::proportional(10.5)).max(5.0) + 4.0;
    let plus_w = text_w(&p, "+", FontId::proportional(10.5)).max(5.0) + 4.0;
    let key_ws: Vec<f32> = keys
        .iter()
        .map(|k| text_w(&p, k, kbd_font.clone()) + 10.0)
        .collect();
    let total_w = label_w
        + 6.0
        + key_ws[0]
        + if keys.len() > 1 {
            2.0 + sep_w + 2.0 + key_ws[1]
        } else {
            0.0
        }
        + 2.0
        + plus_w
        + 2.0
        + key_ws[keys.len() - 1];
    let mut sx = card.right() - 24.0 - total_w;
    let my = y + ribbon_h * 0.5 - 9.5;
    p.text(
        Pos2::new(sx, my + 9.5),
        Align2::LEFT_CENTER,
        meta_label,
        FontId::proportional(10.5),
        pal.muted,
    );
    sx += label_w + 6.0;
    let draw_kbd = |p: &egui::Painter, x: f32, w: f32, text: &str| {
        let kr = Rect::from_min_size(Pos2::new(x, my), Vec2::new(w, 19.0));
        p.rect_filled(kr, CornerRadius::same(5), pal.hover_bg);
        p.rect_stroke(
            kr,
            CornerRadius::same(5),
            Stroke::new(1.0, pal.line_strong),
            StrokeKind::Inside,
        );
        p.text(
            kr.center(),
            Align2::CENTER_CENTER,
            text,
            kbd_font.clone(),
            pal.ink_soft,
        );
    };
    draw_kbd(&p, sx, key_ws[0], keys[0]);
    sx += key_ws[0] + 2.0;
    if keys.len() > 1 {
        p.text(
            Pos2::new(sx + sep_w * 0.5 - 2.0, my + 9.5),
            Align2::CENTER_CENTER,
            "/",
            FontId::proportional(10.5),
            pal.muted,
        );
        sx += sep_w + 2.0;
        draw_kbd(&p, sx, key_ws[1], keys[1]);
        sx += key_ws[1] + 2.0;
    }
    p.text(
        Pos2::new(sx + plus_w * 0.5 - 2.0, my + 9.5),
        Align2::CENTER_CENTER,
        "+",
        FontId::proportional(10.5),
        pal.muted,
    );
    sx += plus_w + 2.0;
    draw_kbd(&p, sx, key_ws[keys.len() - 1], keys[keys.len() - 1]);
    y += ribbon_h + 6.0;

    // 模板条：化学与数学统一按每行 6 个的网格换行排列，
    // 超过 6 个模板时自动接第二行（更多则继续按 6 列往下排），不再把右侧模板裁掉。
    let anim_t = (((ctx.input(|i| i.time) - state.list_anim_at) as f32) / 0.26).clamp(0.0, 1.0);
    if anim_t < 1.0 {
        ctx.request_repaint();
    }
    let anim = ease_out(anim_t);
    let tpl_row_h = 29.0;
    // 模板胶囊本身 25px 高、点击热区上下各扩 2px；行间距收紧到 1px，
    // 让多行模板看起来更紧凑，避免行与行之间出现明显空档。
    let tpl_gap_y = 1.0;
    let tpl_cols = 6usize;
    let math_list = if chem {
        Vec::new()
    } else {
        crate::render::templates_in_topic(state.stage, state.topic.as_deref())
    };
    let tpl_count = if chem {
        chem_templates(state.chem_cat).len()
    } else {
        math_list.len()
    };
    let tpl_rows = tpl_count.div_ceil(tpl_cols).max(1);
    let tpl_total_h = tpl_rows as f32 * tpl_row_h + tpl_rows.saturating_sub(1) as f32 * tpl_gap_y;
    // 去掉「模板」左侧图标，标题与上方「学段 / 分类」左对齐，
    // 模板网格的起点也与上方分类条容器左缘对齐（card.left() + 58）。
    p.text(
        Pos2::new(card.left() + 22.0, y + tpl_row_h * 0.5),
        Align2::LEFT_CENTER,
        "模板",
        FontId::proportional(10.5),
        pal.muted,
    );
    let tpl_rect = Rect::from_min_size(
        Pos2::new(card.left() + 58.0, y + (1.0 - anim) * 3.0),
        Vec2::new(w - 80.0, tpl_total_h),
    );
    let saved_opacity = ui.opacity();
    ui.set_opacity(saved_opacity * (0.35 + 0.65 * anim));
    let gap_x = 6.0;
    // 化学模板胶囊在六列网格基础上再收窄 6px，避免占满整行显得过宽；
    // 首列仍与「模板」标题及上方分类条左缘对齐。
    let grid_w = if chem {
        (tpl_rect.width() - 36.0).max(24.0)
    } else {
        tpl_rect.width()
    };
    let cell_w = ((grid_w - gap_x * (tpl_cols as f32 - 1.0)) / tpl_cols as f32).max(24.0);
    if chem {
        let list = chem_templates(state.chem_cat);
        ui.scope_builder(
            UiBuilder::new().max_rect(tpl_rect.expand2(Vec2::new(0.0, 3.0))),
            |ui| {
                ui.set_clip_rect(tpl_rect.expand2(Vec2::new(0.0, 3.0)));
                for (row_idx, row) in list.chunks(tpl_cols).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        for item in row {
                            let active =
                                normalize_chem(&state.chem_tex) == normalize_chem(item.raw);
                            if tpl_pill(
                                ui,
                                ctx,
                                &p,
                                pal,
                                accent,
                                item.icon,
                                item.name,
                                active,
                                true,
                                item.note,
                                Some(cell_w),
                            ) {
                                state.chem_tex = item.raw.to_string();
                                state.chem_num = false;
                                state.chem_beat_at = now_secs(ctx);
                                state.editor_focus = true;
                            }
                        }
                    });
                    if row_idx + 1 < tpl_rows {
                        ui.add_space(tpl_gap_y);
                    }
                }
            },
        );
    } else {
        ui.scope_builder(
            UiBuilder::new().max_rect(tpl_rect.expand2(Vec2::new(0.0, 3.0))),
            |ui| {
                ui.set_clip_rect(tpl_rect.expand2(Vec2::new(0.0, 3.0)));
                for (row_idx, row) in math_list.chunks(tpl_cols).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        for item in row {
                            let active = state.block_tex.trim() == item.tex.trim();
                            if tpl_pill(
                                ui,
                                ctx,
                                &p,
                                pal,
                                accent,
                                item.icon,
                                item.name,
                                active,
                                false,
                                item.note,
                                Some(cell_w),
                            ) {
                                state.block_tex = item.tex.to_string();
                                state.block_num = false;
                                state.editor_focus = true;
                            }
                        }
                    });
                    if row_idx + 1 < tpl_rows {
                        ui.add_space(tpl_gap_y);
                    }
                }
            },
        );
    }
    ui.set_opacity(saved_opacity);
    // 模板区高度只按当前分类的实际行数推进，不为其它学段预留看不见的空行。
    // 此前按全局最多 5 行（大学 30 条）固定高度，切到 4 行的研究生 / 博士时，
    // 模板下方会凭空多出一整行空白，主体面板也被压矮。
    y += tpl_total_h + 10.0;

    // ---------------- 主体两列 ----------------
    let foot_h = 58.0;
    let body = Rect::from_min_max(
        Pos2::new(card.left() + 22.0, y),
        Pos2::new(card.right() - 22.0, card.bottom() - foot_h - 8.0),
    );
    let gap = 14.0;
    let lw = (body.width() - gap) * 1.06 / 2.0;
    let left_pane = Rect::from_min_size(body.min, Vec2::new(lw, body.height()));
    let right_pane = Rect::from_min_max(Pos2::new(body.left() + lw + gap, body.top()), body.max);
    // 参考页 `.fx-pane`：hover-bg 88% 透明底 + line-strong 描边；
    // 预览栏额外叠 primary / primary-2 两团径向柔光与 table-head 65% 底色。
    let pane_bg = Pal::alpha(pal.hover_bg, 0.88);
    let preview_bg = lerp_color(pal.card, pal.table_head, 0.65);
    p.rect_filled(left_pane, CornerRadius::same(16), pane_bg);
    p.rect_stroke(
        left_pane,
        CornerRadius::same(16),
        Stroke::new(1.0, pal.line_strong),
        StrokeKind::Inside,
    );
    p.rect_filled(right_pane, CornerRadius::same(16), preview_bg);
    {
        let rp = ui.painter_at(right_pane);
        paint_radial_glow(
            &rp,
            Pos2::new(
                right_pane.left() + right_pane.width() * 0.15,
                right_pane.top(),
            ),
            right_pane.width() * 0.55,
            Pal::alpha(pal.a, if dark { 0.12 } else { 0.09 }),
        );
        paint_radial_glow(
            &rp,
            Pos2::new(right_pane.right(), right_pane.bottom()),
            right_pane.width() * 0.55,
            Pal::alpha(pal.a3, if dark { 0.11 } else { 0.08 }),
        );
    }
    p.rect_stroke(
        right_pane,
        CornerRadius::same(16),
        Stroke::new(1.0, pal.line_strong),
        StrokeKind::Inside,
    );

    // 左栏
    let lh = 46.0;
    let lh_rect = Rect::from_min_size(left_pane.min, Vec2::new(left_pane.width(), lh));
    p.rect_filled(
        lh_rect,
        CornerRadius {
            nw: 16,
            ne: 16,
            sw: 0,
            se: 0,
        },
        Pal::alpha(pal.card, 0.62),
    );
    p.line_segment(
        [lh_rect.left_bottom(), lh_rect.right_bottom()],
        Stroke::new(1.0, pal.line),
    );
    let lic = Rect::from_center_size(
        Pos2::new(lh_rect.left() + 27.0, lh_rect.center().y),
        Vec2::splat(24.0),
    );
    p.rect_filled(lic, CornerRadius::same(8), Pal::alpha(accent, 0.09));
    draw_code_icon(&p, lic.center(), accent);
    let title_x = lh_rect.left() + 47.0;
    let left_title = if chem {
        "化学反应式编辑区"
    } else {
        "TeX 编辑区"
    };
    p.text(
        Pos2::new(title_x, lh_rect.center().y),
        Align2::LEFT_CENTER,
        left_title,
        bold(12.0),
        pal.ink,
    );
    // 自动换行开关：默认开启，长公式在编辑区内折行；关闭后长行横向滚动，
    // 底部会出现可拖动的横向滚动条。
    let wrap_pill = "自动换行";
    let ww3 = text_w(&p, wrap_pill, bold(10.0)) + 16.0;
    let wr3 = Rect::from_min_size(
        Pos2::new(lh_rect.right() - 13.0 - ww3, lh_rect.center().y - 10.0),
        Vec2::new(ww3, 20.0),
    );
    let wrap_resp = ui
        .interact(
            wr3,
            ui.scope_id().with("fx_editor_wrap_toggle"),
            Sense::click(),
        )
        .on_hover_text(if state.editor_wrap {
            "自动换行已开启，点击改为横向滚动"
        } else {
            "横向滚动已开启，点击改为自动换行"
        })
        .on_hover_cursor(CursorIcon::PointingHand);
    if state.editor_wrap {
        p.rect_filled(wr3, CornerRadius::same(10), Pal::alpha(accent, 0.12));
        p.rect_stroke(
            wr3,
            CornerRadius::same(10),
            Stroke::new(1.0, Pal::alpha(accent, 0.45)),
            StrokeKind::Inside,
        );
    } else if wrap_resp.hovered() {
        p.rect_filled(wr3, CornerRadius::same(10), pal.hover_bg);
    } else {
        p.rect_filled(wr3, CornerRadius::same(10), Pal::alpha(pal.ink, 0.05));
        p.rect_stroke(
            wr3,
            CornerRadius::same(10),
            Stroke::new(1.0, pal.line),
            StrokeKind::Inside,
        );
    }
    p.text(
        wr3.center(),
        Align2::CENTER_CENTER,
        wrap_pill,
        bold(10.0),
        if state.editor_wrap {
            accent
        } else {
            pal.ink_soft
        },
    );
    if wrap_resp.clicked() {
        state.editor_wrap = !state.editor_wrap;
    }

    // 快捷符号条：跟随主题的柔和高亮面板 + 更大的圆角符号芯片。
    // 化学用青绿强调色、数学用靛紫强调色，按钮 30px 高、12.5px 字号，
    // 悬停上浮并染上强调色描边，避免原版小灰块与弹窗背景格格不入。
    let sym_y = lh_rect.bottom();
    let sym_h = 48.0;
    let strip_rect = Rect::from_min_size(
        Pos2::new(left_pane.left() + 1.0, sym_y),
        Vec2::new(left_pane.width() - 2.0, sym_h),
    );
    let strip_bg = if dark {
        lerp_color(pal.hover_bg, accent, 0.055)
    } else {
        lerp_color(pal.hover_bg, accent, 0.032)
    };
    p.rect_filled(strip_rect, 0.0, strip_bg);
    p.line_segment(
        [strip_rect.left_top(), strip_rect.right_top()],
        Stroke::new(1.0, Pal::alpha(pal.line, 0.75)),
    );
    p.line_segment(
        [strip_rect.left_bottom(), strip_rect.right_bottom()],
        Stroke::new(1.0, pal.line),
    );
    let sym_rect = Rect::from_min_max(
        Pos2::new(strip_rect.left() + 12.0, strip_rect.top() + 9.0),
        Pos2::new(strip_rect.right() - 12.0, strip_rect.top() + 39.0),
    );
    let syms: &[FormulaSymbol] = if chem { &CHEM_SYMBOLS } else { &BLOCK_SYMBOLS };
    let sym_area_id = if chem {
        "fx_chem_syms"
    } else {
        "fx_block_syms"
    };
    let mut sym_clicked: Option<usize> = None;
    let sym_font = FontId::proportional(12.5);
    let lb_font = bold(10.5);
    scroll_strip(ui, sym_rect, 30.0, egui::Id::unique(sym_area_id), |ui| {
        // 必须使用 ScrollArea 子 Ui 的 painter（带 sym_rect 裁剪后的 clip rect），
        // 不能复用外层无边界的 `p`，否则横向滚动的符号会画进右侧预览区。
        let p = ui.painter().clone();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            // 左侧标题：强调色短竖条 + 加粗标题，像一条真正的工具分区标题。
            let lb = "快捷符号";
            let lw = text_w(&p, lb, lb_font.clone()) + 14.0;
            let (lr, _) = ui.allocate_exact_size(Vec2::new(lw, 30.0), Sense::hover());
            let bar = Rect::from_center_size(
                Pos2::new(lr.left() + 1.5, lr.center().y),
                Vec2::new(3.0, 15.0),
            );
            p.rect_filled(bar, CornerRadius::same(2), accent);
            p.text(
                Pos2::new(lr.left() + 10.0, lr.center().y),
                Align2::LEFT_CENTER,
                lb,
                lb_font.clone(),
                pal.ink_soft,
            );
            let (div, _) = ui.allocate_exact_size(Vec2::new(11.0, 30.0), Sense::hover());
            p.line_segment(
                [
                    Pos2::new(div.center().x, div.center().y - 7.0),
                    Pos2::new(div.center().x, div.center().y + 7.0),
                ],
                Stroke::new(1.0, pal.line_strong),
            );
            for (i, sym) in syms.iter().enumerate() {
                let label = sym.label;
                let bw = (text_w(&p, label, sym_font.clone()) + 26.0).max(38.0);
                let r = Rect::from_min_size(ui.cursor().min, Vec2::new(bw, 30.0));
                let resp = ui.allocate_rect(r, Sense::click());
                let ht = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.16);
                let down = resp.is_pointer_button_down_on();
                // :hover → translateY(-1.5px)；:active → scale(.96)
                let draw_r = if down {
                    r.expand2(Vec2::new(-bw * 0.02, -1.5))
                } else if ht > 0.0 {
                    r.translate(Vec2::new(0.0, -1.5 * ht))
                } else {
                    r
                };
                let rest_bg = if dark {
                    lerp_color(pal.hover_bg, accent, 0.055)
                } else {
                    lerp_color(pal.card, accent, 0.028)
                };
                let hover_bg = if dark {
                    lerp_color(pal.card, accent, 0.20)
                } else {
                    lerp_color(pal.card, accent, 0.10)
                };
                let bg = lerp_color(rest_bg, hover_bg, ht);
                let radius = CornerRadius::same(9);
                p.rect_filled(draw_r, radius, bg);
                p.rect_stroke(
                    draw_r,
                    radius,
                    Stroke::new(
                        1.0,
                        if ht > 0.0 {
                            Pal::alpha(accent, 0.52)
                        } else {
                            if dark {
                                Pal::alpha(pal.ink, 0.16)
                            } else {
                                Pal::alpha(pal.ink, 0.11)
                            }
                        },
                    ),
                    StrokeKind::Inside,
                );
                p.text(
                    draw_r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    sym_font.clone(),
                    lerp_color(pal.ink_soft, accent, ht),
                );
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                let resp = if sym.title.is_empty() {
                    resp
                } else {
                    resp.on_hover_text(sym.title)
                };
                if resp.clicked() {
                    sym_clicked = Some(i);
                }
            }
        });
    });

    // 代码编辑区
    let hint_h = 28.0;
    let edit_area = Rect::from_min_max(
        Pos2::new(left_pane.left() + 1.0, sym_y + sym_h),
        Pos2::new(left_pane.right() - 1.0, left_pane.bottom() - hint_h - 1.0),
    );
    // 行号 gutter
    let gutter_w = 42.0;
    let editor_id = egui::Id::unique(if chem {
        "fx_chem_editor"
    } else {
        "fx_block_editor"
    });
    let tex_ref = if chem {
        &mut state.chem_tex
    } else {
        &mut state.block_tex
    };
    // 代码编辑区底色：参考页 `.fx-code-wrap` 竖向渐变（化学 3.2%→card，其它 2.5%→1%）。
    let (wrap_top, wrap_bot) = if chem {
        (lerp_color(pal.card, accent, 0.032), pal.card)
    } else {
        (
            lerp_color(pal.card, accent, 0.025),
            lerp_color(pal.card, accent, 0.010),
        )
    };
    paint_vertical_gradient_rounded(&p, edit_area, 0, wrap_top, wrap_bot);
    // 行号 gutter：primary 3% 底 + 右侧分隔线。
    let gutter_rect = Rect::from_min_max(
        edit_area.min,
        Pos2::new(edit_area.left() + gutter_w, edit_area.bottom()),
    );
    p.rect_filled(
        gutter_rect,
        0.0,
        Pal::alpha(accent, if dark { 0.05 } else { 0.03 }),
    );
    p.line_segment(
        [
            Pos2::new(edit_area.left() + gutter_w, edit_area.top()),
            Pos2::new(edit_area.left() + gutter_w, edit_area.bottom()),
        ],
        Stroke::new(1.0, pal.line),
    );
    let lines = tex_ref.split('\n').count().max(18);
    for i in 0..lines {
        let ly = edit_area.top() + 15.0 + i as f32 * 25.0 + 8.0;
        if ly > edit_area.bottom() - 4.0 {
            break;
        }
        p.text(
            Pos2::new(edit_area.left() + gutter_w - 9.0, ly),
            Align2::RIGHT_CENTER,
            format!("{}", i + 1),
            mono(10.5),
            Pal::alpha(pal.muted, 0.65),
        );
    }
    let text_area = Rect::from_min_max(
        Pos2::new(edit_area.left() + gutter_w, edit_area.top()),
        edit_area.max,
    );
    let placeholder = if chem {
        "在这里输入化学反应式，例如：\n2H2 + O2 ->[点燃] 2H2O"
    } else {
        "在这里输入 LaTeX，例如：\n\\frac{a}{b}"
    };
    let mut submit_key = false;
    let mut tab_key = false;
    let mut editor_resp = None;
    let mut cursor_char = None;
    let mut editor_has_focus = false;
    let mut accept_ghost = false;
    let ghost_kind = formula_completion_kind(kind);
    let ghost_can_accept = ghost.as_ref().is_some_and(|g| {
        !g.text.is_empty()
            && Some(g.kind) == ghost_kind
            && g.edit_target == state.edit_target
            && !state.editor_has_selection
            && state.editor_cursor == Some(tex_ref.chars().count())
            && g.cursor == tex_ref.chars().count()
            && g.text_hash == formula_token_hash(tex_ref)
    });
    if ghost_can_accept
        && ctx.input(|i| {
            i.key_pressed(egui::Key::Tab)
                && !i.modifiers.shift
                && !i.modifiers.ctrl
                && !i.modifiers.alt
                && !i.modifiers.command
        })
    {
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Tab,
                        pressed: true,
                        ..
                    }
                )
            });
        });
        accept_ghost = true;
    }
    let mut after_cursor_char: Option<usize> = None;
    let mut after_has_selection = false;
    // 编辑框至少铺满可见编辑面板：默认 4 行高度只覆盖正文上方一小块，
    // 点击面板下方空白或行号 gutter 会让 TextEdit 失焦，回车便穿透回主编辑区。
    let visible_rows = (((text_area.height() - 30.0) / 25.0).ceil() as usize).max(4);
    let wrap_enabled = state.editor_wrap;
    // 编辑区文本实际可用宽度（扣除左右各 16px 内边距，再预留滚动条宽度）。
    let editor_text_w = (text_area.width() - 32.0 - 8.0).max(40.0);
    let saved_visuals = ui.visuals().clone();
    ui.scope_builder(UiBuilder::new().max_rect(text_area), |ui| {
        ui.set_clip_rect(text_area);
        ui.visuals_mut().override_text_color = Some(pal.ink);
        ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
        ui.visuals_mut().selection.bg_fill = Pal::alpha(accent, 0.25);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::both()
            .id_salt((editor_id, "scroll"))
            .max_width(text_area.width())
            .max_height(text_area.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let font = mono(14.0);
                let mut layouter =
                    |ui: &egui::Ui, string: &dyn egui::TextBuffer, wrap_width: f32| {
                        let mut job = egui::text::LayoutJob::default();
                        // 自动换行开启时始终按编辑区可见宽度折行（含超长 LaTeX 命令），
                        // 不再因为 TextEdit 传入无限 wrap_width 而撑爆外层弹窗；
                        // 关闭换行时保持无限宽，配合 ScrollArea::both 出现横向滚动条。
                        job.wrap.max_width = if wrap_enabled {
                            editor_text_w.min(wrap_width).max(40.0)
                        } else {
                            f32::INFINITY
                        };
                        job.wrap.break_anywhere = wrap_enabled;
                        job.append(
                            string.as_str(),
                            0.0,
                            egui::text::TextFormat {
                                font_id: font.clone(),
                                color: pal.ink,
                                line_height: Some(25.0),
                                ..Default::default()
                            },
                        );
                        ui.ctx().fonts_mut(|f| f.layout_job(job))
                    };
                let out = egui::TextEdit::multiline(tex_ref)
                    .id(editor_id)
                    .frame(egui::Frame::NONE)
                    .desired_width(if wrap_enabled {
                        editor_text_w
                    } else {
                        f32::INFINITY
                    })
                    .desired_rows(visible_rows)
                    .margin(Margin {
                        left: 16,
                        right: 16,
                        top: 15,
                        bottom: 15,
                    })
                    .hint_text(
                        egui::RichText::new(placeholder)
                            .color(pal.muted)
                            .font(font.clone()),
                    )
                    .layouter(&mut layouter)
                    .show(ui);
                if state.editor_focus {
                    out.response.request_focus();
                    if out.response.has_focus() {
                        state.editor_focus = false;
                    }
                }
                editor_resp = Some(out.response.clone());
                cursor_char = out.cursor_range.map(|r| r.primary.index.0);
                let has_sel = out
                    .cursor_range
                    .is_some_and(|r| r.primary.index != r.secondary.index);
                after_cursor_char = cursor_char;
                after_has_selection = has_sel;
                let has_focus = out.response.has_focus();
                editor_has_focus = has_focus;
                if has_focus
                    && !has_sel
                    && let Some(g) = ghost.as_ref()
                    && !g.text.is_empty()
                    && Some(g.kind) == ghost_kind
                    && g.edit_target == state.edit_target
                    && out.galley.text().chars().count() == g.cursor
                    && cursor_char == Some(g.cursor)
                    && g.text_hash == formula_token_hash(out.galley.text())
                {
                    crate::editor::paint_ghost_text(
                        ui,
                        theme,
                        &out,
                        &g.text,
                        g.cursor,
                        14.0,
                        FontFamily::Monospace,
                    );
                }
                if has_focus {
                    ui.input(|i| {
                        for ev in &i.events {
                            if let egui::Event::Key {
                                key,
                                pressed: true,
                                modifiers,
                                ..
                            } = ev
                            {
                                if *key == egui::Key::Enter && (modifiers.command || modifiers.ctrl)
                                {
                                    submit_key = true;
                                } else if *key == egui::Key::Tab {
                                    tab_key = true;
                                }
                            }
                        }
                    });
                }
            });
    });
    ui.visuals_mut().clone_from(&saved_visuals);
    // 只在 TextEdit 真正给出光标时覆盖：接受幽灵续写后的那一帧可能正处于
    // request_focus 生效前，cursor_range 暂时为 None；若把 last cursor 清掉，
    // 下一帧续写快照会变成 None，正在等待/显示的幽灵会被误判过期清掉。
    if let Some(cursor) = after_cursor_char {
        state.editor_cursor = Some(cursor);
        state.editor_has_selection = after_has_selection;
    }
    state.editor_active = editor_has_focus;

    // 点击编辑面板任意空白 / 行号区都收回焦点，避免失焦后回车落到后台编辑器。
    let clicked_editor_panel = ctx.input(|i| i.pointer.primary_clicked())
        && ctx
            .pointer_interact_pos()
            .is_some_and(|pos| edit_area.contains(pos));
    if clicked_editor_panel && !editor_has_focus {
        let chars: Vec<char> = tex_ref.chars().collect();
        let at = cursor_char.unwrap_or(chars.len()).min(chars.len());
        if let Some(mut ts) = egui::TextEdit::load_state(ctx, editor_id) {
            ts.cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
            ts.store(ctx, editor_id);
        }
        if let Some(resp) = editor_resp.as_ref() {
            resp.request_focus();
        }
    }

    // 快捷符号点击：在光标处插入
    if let Some(i) = sym_clicked {
        let sym = syms[i];
        let chars: Vec<char> = tex_ref.chars().collect();
        let at = cursor_char.unwrap_or(chars.len()).min(chars.len());
        let ins_chars: Vec<char> = sym.insert.chars().collect();
        let mut next: String = chars[..at].iter().collect();
        next.extend(ins_chars.iter());
        next.extend(chars[at..].iter());
        *tex_ref = next;
        let caret = (at + ins_chars.len() - sym.back.min(ins_chars.len())) as i32;
        if let Some(mut ts) = egui::TextEdit::load_state(ctx, editor_id) {
            ts.cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret as usize))));
            ts.store(ctx, editor_id);
        }
        if let Some(resp) = editor_resp.as_ref() {
            resp.request_focus();
        }
    }
    if accept_ghost && let Some(g) = ghost.take() {
        let chars: Vec<char> = tex_ref.chars().collect();
        let at = cursor_char.unwrap_or(chars.len()).min(chars.len());
        let ins_chars: Vec<char> = g.text.chars().collect();
        let mut next: String = chars[..at].iter().collect();
        next.extend(ins_chars.iter());
        next.extend(chars[at..].iter());
        *tex_ref = next;
        let caret = at + ins_chars.len();
        if let Some(mut ts) = egui::TextEdit::load_state(ctx, editor_id) {
            ts.cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            ts.store(ctx, editor_id);
        }
        if let Some(resp) = editor_resp.as_ref() {
            resp.request_focus();
        }
        state.editor_focus = true;
        state.editor_cursor = Some(caret);
        state.editor_active = true;
        state.editor_has_selection = false;
        tab_key = false;
        ctx.request_repaint();
    }
    if tab_key {
        let chars: Vec<char> = tex_ref.chars().collect();
        let at = cursor_char.unwrap_or(chars.len()).min(chars.len());
        let mut next: String = chars[..at].iter().collect();
        next.push_str("  ");
        next.extend(chars[at..].iter());
        *tex_ref = next;
        if let Some(mut ts) = egui::TextEdit::load_state(ctx, editor_id) {
            ts.cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new((at + 2) as usize))));
            ts.store(ctx, editor_id);
        }
    }

    // 左栏底部说明（参考页 `.fx-ed-foot`：card 55% 底 + 顶部 hairline）
    let ed_foot = Rect::from_min_max(
        Pos2::new(left_pane.left() + 1.0, left_pane.bottom() - hint_h - 1.0),
        Pos2::new(left_pane.right() - 1.0, left_pane.bottom() - 1.0),
    );
    p.rect_filled(ed_foot, 0.0, Pal::alpha(pal.card, 0.55));
    p.line_segment(
        [ed_foot.left_top(), ed_foot.right_top()],
        Stroke::new(1.0, pal.line),
    );
    let hint_y = ed_foot.center().y;
    let left_hint = if chem {
        "支持条件箭头、可逆反应、↑↓、电荷与 ΔH"
    } else {
        "支持分式、根号、求和、矩阵与多行对齐"
    };
    p.text(
        Pos2::new(left_pane.left() + 14.0, hint_y),
        Align2::LEFT_CENTER,
        left_hint,
        FontId::proportional(10.0),
        pal.muted,
    );
    let ghost_hint = ghost.as_ref().is_some_and(|g| {
        !g.text.is_empty() && Some(g.kind) == ghost_kind && g.edit_target == state.edit_target
    });
    let right_hint = if ghost_hint {
        if cfg!(target_os = "macos") {
            "Tab 接受续写 · ⌘ + Enter 插入"
        } else {
            "Tab 接受续写 · Ctrl + Enter 插入"
        }
    } else if cfg!(target_os = "macos") {
        "Tab 缩进 · ⌘ + Enter 插入"
    } else {
        "Tab 缩进 · Ctrl + Enter 插入"
    };
    p.text(
        Pos2::new(left_pane.right() - 14.0, hint_y),
        Align2::RIGHT_CENTER,
        right_hint,
        FontId::proportional(10.0),
        pal.muted,
    );

    // ---------------- 右栏：实时预览 ----------------
    let rh_rect = Rect::from_min_size(right_pane.min, Vec2::new(right_pane.width(), 46.0));
    p.rect_filled(
        rh_rect,
        CornerRadius {
            nw: 16,
            ne: 16,
            sw: 0,
            se: 0,
        },
        Pal::alpha(pal.card, 0.62),
    );
    p.line_segment(
        [rh_rect.left_bottom(), rh_rect.right_bottom()],
        Stroke::new(1.0, pal.line),
    );
    let ric = Rect::from_center_size(
        Pos2::new(rh_rect.left() + 27.0, rh_rect.center().y),
        Vec2::splat(24.0),
    );
    p.rect_filled(ric, CornerRadius::same(8), Pal::alpha(accent, 0.09));
    draw_eye_icon(&p, ric.center(), accent);
    let rtitle_x = rh_rect.left() + 47.0;
    let rtitle = "实时预览";
    p.text(
        Pos2::new(rtitle_x, rh_rect.center().y),
        Align2::LEFT_CENTER,
        rtitle,
        bold(12.0),
        pal.ink,
    );
    let live_w = 9.5 + text_w(&p, "LIVE", bold(9.5)) + 10.0 + 8.0;
    let lr = Rect::from_min_size(
        Pos2::new(rh_rect.right() - 13.0 - live_w, rh_rect.center().y - 10.0),
        Vec2::new(live_w, 20.0),
    );
    p.rect_filled(lr, CornerRadius::same(10), Pal::alpha(pal.ok, 0.08));
    p.rect_stroke(
        lr,
        CornerRadius::same(10),
        Stroke::new(1.0, Pal::alpha(pal.ok, 0.18)),
        StrokeKind::Inside,
    );
    let pulse = 0.55 + 0.45 * (elapsed * 3.2).sin().abs();
    p.circle_stroke(
        Pos2::new(lr.left() + 8.0 + 3.0, lr.center().y),
        4.4,
        Stroke::new(1.0, Pal::alpha(pal.ok, 0.10 * pulse)),
    );
    p.circle_filled(Pos2::new(lr.left() + 8.0 + 3.0, lr.center().y), 3.0, pal.ok);
    p.text(
        Pos2::new(lr.left() + 8.0 + 9.5, lr.center().y),
        Align2::LEFT_CENTER,
        "LIVE",
        bold(9.5),
        pal.ok,
    );

    let pv_foot_h = 34.0;
    let stage_rect = Rect::from_min_max(
        Pos2::new(right_pane.left() + 1.0, rh_rect.bottom()),
        Pos2::new(
            right_pane.right() - 1.0,
            right_pane.bottom() - pv_foot_h - 1.0,
        ),
    );
    // 点阵背景：参考页 `.fx-stage` 为 primary 18% 的 1px 圆点、18px 网格，
    // 外加 `::before` 中央透明 → 边缘 card 64% 的椭圆渐隐。
    {
        let sp = ui.painter_at(stage_rect);
        let dot_col = Pal::alpha(pal.a, 0.18);
        let mut gy = stage_rect.top() + 17.0;
        while gy < stage_rect.bottom() {
            let mut gx = stage_rect.left() + 17.0;
            while gx < stage_rect.right() {
                sp.circle_filled(Pos2::new(gx, gy), 1.0, dot_col);
                gx += 18.0;
            }
            gy += 18.0;
        }
        paint_stage_vignette(&sp, stage_rect, pal.card, 0.64);
    }

    let tex_snapshot = tex_ref.trim().to_string();
    let tex_trim = tex_snapshot.as_str();
    let check_ok;
    let check_warn;
    let check_msg: String;
    let check_empty = tex_trim.is_empty();
    if chem {
        let c = validate_chem(tex_trim);
        check_ok = c.ok;
        check_warn = c.warn;
        check_msg = c.msg;
    } else {
        let c = validate_tex(tex_trim);
        check_ok = c.ok;
        check_warn = c.warn;
        check_msg = c.msg;
    }
    let show_num = if chem {
        state.chem_num
    } else {
        state.block_num
    };
    let (clean, explicit_tag) = if chem {
        let norm = normalize_chem(tex_trim);
        (norm, None)
    } else {
        let (c, t) = split_tag(tex_trim);
        (c.trim().to_string(), t)
    };
    let tag_text = explicit_tag.clone().or_else(|| {
        if show_num {
            let t = state.tag_text.trim();
            Some(if t.is_empty() { "1" } else { t }.to_string())
        } else {
            None
        }
    });

    let alert_h = if !check_empty && (!check_ok || check_warn) {
        34.0
    } else {
        0.0
    };
    let pv_foot_rect = Rect::from_min_max(
        Pos2::new(
            right_pane.left() + 1.0,
            right_pane.bottom() - pv_foot_h - 1.0,
        ),
        Pos2::new(right_pane.right() - 1.0, right_pane.bottom() - 1.0),
    );
    let preview_center = Pos2::new(
        stage_rect.center().x,
        stage_rect.center().y - alert_h * 0.35,
    );

    if check_empty {
        // 空状态：参考页 `.fx-pv-empty`（46×46 圆角 14 / primary 8% 底 /
        // primary 30% 虚线描边 + 两行说明）。化学为 ⚗ 器皿，其它为代码块图标。
        let empty_box =
            Rect::from_center_size(preview_center + Vec2::new(0.0, -18.0), Vec2::splat(46.0));
        p.rect_filled(empty_box, CornerRadius::same(14), Pal::alpha(pal.a, 0.08));
        paint_dashed_round_rect(
            &p,
            empty_box,
            14.0,
            Stroke::new(1.0, Pal::alpha(pal.a, 0.30)),
        );
        if chem {
            draw_flask_icon(&p, empty_box.shrink(11.0), pal.a);
        } else {
            draw_code_icon(&p, empty_box.center(), pal.muted);
        }
        p.text(
            preview_center + Vec2::new(0.0, 24.0),
            Align2::CENTER_CENTER,
            if chem {
                "等待输入化学反应式"
            } else {
                "等待输入公式"
            },
            bold(13.0),
            pal.ink,
        );
        p.text(
            preview_center + Vec2::new(0.0, 44.0),
            Align2::CENTER_CENTER,
            if chem {
                "在左侧写下反应式，右侧会实时渲染"
            } else {
                "在左侧写入 LaTeX，右侧会实时渲染"
            },
            FontId::proportional(11.0),
            pal.muted,
        );
    } else if chem
        && (clean.is_empty() || (tex_trim.starts_with("\\ce{") && !tex_trim.ends_with('}')))
    {
        // 反应式尚未闭合（\ce{ 缺右花括号或内容为空）时的中间态。
        let empty_box =
            Rect::from_center_size(preview_center + Vec2::new(0.0, -18.0), Vec2::splat(46.0));
        p.rect_filled(empty_box, CornerRadius::same(14), Pal::alpha(pal.a, 0.08));
        paint_dashed_round_rect(
            &p,
            empty_box,
            14.0,
            Stroke::new(1.0, Pal::alpha(pal.a, 0.30)),
        );
        draw_flask_icon(&p, empty_box.shrink(11.0), pal.a);
        p.text(
            preview_center + Vec2::new(0.0, 24.0),
            Align2::CENTER_CENTER,
            "反应式尚未写完",
            bold(13.0),
            pal.ink,
        );
        p.text(
            preview_center + Vec2::new(0.0, 44.0),
            Align2::CENTER_CENTER,
            "补全 \\ce{...} 后将在此预览",
            FontId::proportional(11.0),
            pal.muted,
        );
    } else if chem {
        // ---------------- 化学式：专用排版渲染（参考页 renderChem） ----------------
        // 与文档内插入后的化学公式块共用同一套主题推导配色，
        // 避免实时预览（旧版写死靛蓝）和插入后（主题 accent）颜色对不上。
        let chem_pal = ChemPalette::from_theme(theme);

        // 编号：斜体 15px 衬线，与玻璃卡片作为整体居中（参考页 `.fx-display` gap:16）。
        let tag_layout = tag_text.as_ref().map(|tag| {
            let mut job = egui::text::LayoutJob::simple(
                format!("({tag})"),
                FontId::proportional(15.0),
                pal.muted,
                f32::INFINITY,
            );
            for sec in &mut job.sections {
                sec.format.italics = true;
            }
            p.layout_job(job)
        });
        let tag_w = tag_layout
            .as_ref()
            .map(|g| g.size().x + 16.0)
            .unwrap_or(0.0);

        // 可用内容宽度（舞台左右 24 内边距 + 玻璃卡左右 30 内边距 + 编号预留）。
        let avail_content_w = (stage_rect.width() - 48.0 - 60.0 - tag_w).max(80.0);
        let mut fs = chem_preview_font_size(&clean);
        loop {
            let probe = chem_layout(ctx, &clean, fs, &chem_pal);
            if probe.flow_width <= avail_content_w || fs <= 12.0 {
                break;
            }
            fs -= 1.0;
        }
        let fitted = chem_layout(ctx, &clean, fs, &chem_pal);
        let content_w = fitted.flow_width;

        // 模板 / 分类切换 / 编号开关触发 `.beat`（280ms，scale .975 → 1 轻微回弹）。
        let now = now_secs(ctx);
        if state.chem_beat_at <= 0.0 {
            state.chem_beat_at = now;
        }
        let bt = ((now - state.chem_beat_at) as f32 / 0.28).clamp(0.0, 1.0);
        if bt < 1.0 {
            ctx.request_repaint();
        }
        let beat = ease_out_back(bt);
        // 预览字号始终保持整数：小数物理字号会让字形栅格化发虚。
        let fs_anim = (fs * (0.975 + 0.025 * beat)).round().clamp(fs - 1.0, fs);
        let animated = chem_layout(ctx, &clean, fs_anim, &chem_pal);

        // 玻璃卡片：`min-width:240px; padding:26px 30px; border-radius:16px;
        // background: card 86%; border: line-strong`。
        let box_w = (content_w + 60.0).max(240.0);
        let content_h = fitted.bounds.height().max(fs * 1.35);
        let box_h = content_h + 52.0;
        let group_center_x = preview_center.x - tag_w * 0.5;
        let glass = Rect::from_center_size(
            Pos2::new(group_center_x, preview_center.y),
            Vec2::new(box_w, box_h),
        );
        paint_soft_shadow(
            &p,
            glass,
            16,
            if dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 120)
            } else {
                Color32::from_rgba_unmultiplied(30, 41, 90, 40)
            },
            10.0,
            26.0,
        );
        p.rect_filled(glass, CornerRadius::same(16), Pal::alpha(pal.card, 0.86));
        p.rect_stroke(
            glass,
            CornerRadius::same(16),
            Stroke::new(1.0, pal.line_strong),
            StrokeKind::Inside,
        );
        animated.paint_centered(&p, glass.center());
        if let Some(galley) = tag_layout {
            let pos = Pos2::new(
                glass.right() + 16.0,
                glass.center().y - galley.size().y * 0.5,
            );
            p.galley(pos, galley, pal.muted);
        }
    } else {
        // ---------------- 数学公式：沿用 RaTeX Display 渲染 ----------------
        let render_tex = clean.clone();
        let tag_reserved = if tag_text.is_some() { 42.0 } else { 0.0 };
        let avail_w = (stage_rect.width() - 64.0 - tag_reserved).max(60.0);
        let avail_h = (stage_rect.height() - 44.0 - alert_h).max(40.0);
        let mut rendered = None;
        if !render_tex.is_empty() {
            let mut fs = 25.0_f32;
            while fs >= 15.0 {
                if let Some(r) = cache.shapes(&render_tex, fs, MathDisplay::Display) {
                    if r.size.x <= avail_w || fs <= 15.0 {
                        rendered = Some(r);
                        break;
                    }
                }
                fs -= 0.5;
            }
        }
        if let Some(r) = rendered {
            let scale = (avail_w / r.size.x.max(1.0))
                .min(avail_h / r.size.y.max(1.0))
                .min(1.0);
            let size = r.size * scale;
            let box_w = (size.x + 56.0).max(190.0);
            let box_h = (size.y + 48.0).max(96.0);
            let glass = Rect::from_center_size(preview_center, Vec2::new(box_w, box_h));
            paint_soft_shadow(
                &p,
                glass,
                16,
                if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 120)
                } else {
                    Color32::from_rgba_unmultiplied(30, 41, 90, 40)
                },
                10.0,
                26.0,
            );
            p.rect_filled(
                glass,
                CornerRadius::same(16),
                if dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                } else {
                    Color32::from_white_alpha(228)
                },
            );
            p.rect_stroke(
                glass,
                CornerRadius::same(16),
                Stroke::new(1.0, pal.line_strong),
                StrokeKind::Inside,
            );
            let origin = Pos2::new(
                glass.center().x - size.x * 0.5,
                glass.center().y - size.y * 0.5,
            );
            for shape in transform_shapes(&r.shapes, origin, scale, pal.ink, ctx.pixels_per_point())
            {
                p.add(shape);
            }
            if let Some(tag) = tag_text.as_deref() {
                let mut job = egui::text::LayoutJob::simple(
                    format!("({tag})"),
                    FontId::proportional(15.0),
                    pal.muted,
                    f32::INFINITY,
                );
                for sec in &mut job.sections {
                    sec.format.italics = true;
                }
                let galley = p.layout_job(job);
                let pos = Pos2::new(
                    glass.right() + 16.0,
                    glass.center().y - galley.size().y * 0.5,
                );
                p.galley(pos, galley, pal.muted);
            }
        } else {
            p.text(
                preview_center,
                Align2::CENTER_CENTER,
                "无法解析这段内容，请检查源码写法",
                FontId::proportional(11.5),
                pal.muted,
            );
        }
    }

    // 警告 / 错误提示条
    if alert_h > 0.0 {
        let ar = Rect::from_min_size(
            Pos2::new(
                stage_rect.left() + 14.0,
                stage_rect.bottom() - alert_h - 8.0,
            ),
            Vec2::new(stage_rect.width() - 28.0, alert_h - 4.0),
        );
        let col = if check_ok { pal.warn } else { pal.err };
        p.rect_filled(ar, CornerRadius::same(9), Pal::alpha(col, 0.11));
        p.rect_stroke(
            ar,
            CornerRadius::same(9),
            Stroke::new(1.0, Pal::alpha(col, 0.30)),
            StrokeKind::Inside,
        );
        p.circle_filled(Pos2::new(ar.left() + 14.0, ar.center().y), 3.0, col);
        p.text(
            Pos2::new(ar.left() + 24.0, ar.center().y),
            Align2::LEFT_CENTER,
            check_msg.clone(),
            FontId::proportional(10.5),
            col,
        );
    }

    // pv-foot（参考页 `.fx-pv-foot`：card 68% 底 + 顶部 hairline）
    p.rect_filled(
        pv_foot_rect,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 16,
            se: 16,
        },
        Pal::alpha(pal.card, 0.68),
    );
    p.line_segment(
        [pv_foot_rect.left_top(), pv_foot_rect.right_top()],
        Stroke::new(1.0, pal.line),
    );
    draw_spark_icon(
        &p,
        Pos2::new(pv_foot_rect.left() + 18.0, pv_foot_rect.center().y),
        4.5,
        accent,
    );
    let matched: Option<(&'static str, &'static str)> = if chem {
        chem_templates(state.chem_cat)
            .into_iter()
            .find(|t| normalize_chem(tex_trim) == normalize_chem(t.raw))
            .map(|t| (t.name, t.note))
    } else {
        crate::render::templates_in_topic(state.stage, state.topic.as_deref())
            .into_iter()
            .find(|t| t.tex.trim() == tex_trim)
            .or_else(|| {
                // 手动编辑后仍可能是其他学段的模板
                FormulaStage::ALL
                    .iter()
                    .flat_map(|s| common_formulas(*s).iter())
                    .find(|t| t.tex.trim() == tex_trim)
            })
            .map(|t| (t.name, t.note))
    };
    let foot_text = match matched {
        Some((name, note)) => format!("{name} · {note}"),
        None => {
            if chem {
                "自定义反应式 · 实时化学式渲染".to_string()
            } else {
                "自定义公式 · 实时 TeX 渲染".to_string()
            }
        }
    };
    let foot_text = truncate_chars(&foot_text, 42);
    p.text(
        Pos2::new(pv_foot_rect.left() + 28.0, pv_foot_rect.center().y),
        Align2::LEFT_CENTER,
        foot_text,
        FontId::proportional(10.5),
        pal.muted,
    );
    p.text(
        Pos2::new(pv_foot_rect.right() - 14.0, pv_foot_rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{} 字符", tex_trim.chars().count()),
        FontId::proportional(10.0),
        pal.muted,
    );

    // ---------------- 底部条 ----------------
    // 参考页 `.fx-foot`：card 74% 底 + 顶部分隔线 + 底部随弹窗圆角收口。
    let foot = Rect::from_min_size(
        Pos2::new(card.left(), card.bottom() - foot_h),
        Vec2::new(w, foot_h),
    );
    p.rect_filled(
        foot,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 22,
            se: 22,
        },
        Pal::alpha(pal.card, 0.74),
    );
    p.line_segment(
        [foot.left_top(), foot.right_top()],
        Stroke::new(1.0, pal.line),
    );
    let dot_col = if check_empty {
        pal.muted
    } else if !check_ok {
        pal.err
    } else if check_warn {
        pal.warn
    } else {
        pal.ok
    };
    // `.fx-status i`：7px 圆点 + 3px 同色 14% 光环。
    p.circle_filled(
        Pos2::new(foot.left() + 30.0, foot.center().y),
        6.0,
        Pal::alpha(dot_col, 0.14),
    );
    p.circle_filled(Pos2::new(foot.left() + 30.0, foot.center().y), 3.5, dot_col);
    p.text(
        Pos2::new(foot.left() + 40.0, foot.center().y),
        Align2::LEFT_CENTER,
        check_msg.clone(),
        bold(11.0),
        if check_empty { pal.muted } else { dot_col },
    );

    let can_insert = check_ok && !check_empty;
    let insert_label = if state.edit_target.is_some() {
        "更新公式"
    } else if chem {
        "插入化学式"
    } else {
        "插入公式"
    };
    let ins_w = text_w(&p, insert_label, bold(12.5)) + 32.0;
    let ins_r = Rect::from_min_size(
        Pos2::new(card.right() - 24.0 - ins_w, foot.center().y - 18.0),
        Vec2::new(ins_w, 36.0),
    );
    let cancel_r = Rect::from_min_size(
        Pos2::new(ins_r.left() - 10.0 - 62.0, foot.center().y - 18.0),
        Vec2::new(62.0, 36.0),
    );
    // 显示编号开关
    let sw_w = 32.0;
    let sw_x = cancel_r.left() - 22.0 - sw_w;
    let sw_r = Rect::from_center_size(
        Pos2::new(sw_x + sw_w * 0.5, foot.center().y),
        Vec2::new(sw_w, 19.0),
    );
    let sw_resp = ui.interact(sw_r, ui.scope_id().with("fx_num_switch"), Sense::click());
    let show_num = if chem {
        state.chem_num
    } else {
        state.block_num
    };
    let st = ctx.animate_bool_with_time(sw_resp.id.with("t"), show_num, 0.24);
    let track = if show_num {
        paint_gradient_rounded(&p, sw_r, 10, pal.a, pal.a3);
        sw_r
    } else {
        p.rect_filled(
            sw_r,
            CornerRadius::same(10),
            if dark {
                Pal::alpha(Color32::WHITE, 0.10)
            } else {
                Pal::alpha(pal.ink, 0.10)
            },
        );
        p.rect_stroke(
            sw_r,
            CornerRadius::same(10),
            Stroke::new(1.0, pal.pill_line),
            StrokeKind::Inside,
        );
        sw_r
    };
    let _ = track;
    let knob = Rect::from_center_size(
        Pos2::new(
            lerp_color_f(sw_r.left() + 9.5, sw_r.right() - 9.5, st),
            sw_r.center().y,
        ),
        Vec2::splat(13.0),
    );
    paint_soft_shadow(
        &p,
        knob,
        7,
        Color32::from_rgba_unmultiplied(0, 0, 0, 70),
        1.5,
        5.0,
    );
    p.circle_filled(knob.center(), 6.5, Color32::WHITE);
    let lbl = "显示编号";
    let lw2 = text_w(&p, lbl, FontId::proportional(11.5));
    let sw_gap = 8.0;
    p.text(
        Pos2::new(sw_r.left() - sw_gap, foot.center().y),
        Align2::RIGHT_CENTER,
        lbl,
        FontId::proportional(11.5),
        pal.ink_soft,
    );
    let toggle_group_left = sw_r.left() - sw_gap - lw2;
    if sw_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        if chem {
            state.chem_num = !state.chem_num;
            state.chem_beat_at = now_secs(ctx);
        } else {
            state.block_num = !state.block_num;
        }
        let now_on = if chem {
            state.chem_num
        } else {
            state.block_num
        };
        if now_on && state.tag_text.trim().is_empty() {
            state.tag_text = "1".to_string();
        }
    }

    // 自定义编号：显示编号开启时在「显示编号」标签左侧留出间距后露出输入框，
    // 顺序固定为 `编号 [输入框]   显示编号 [开关]`，避免输入框与标签叠在一起。
    if show_num {
        let num_w = 74.0;
        let num_gap = 12.0;
        let num_r = Rect::from_center_size(
            Pos2::new(toggle_group_left - num_gap - num_w * 0.5, foot.center().y),
            Vec2::new(num_w, 28.0),
        );
        p.text(
            Pos2::new(num_r.left() - 8.0, foot.center().y),
            Align2::RIGHT_CENTER,
            "编号",
            FontId::proportional(11.5),
            pal.ink_soft,
        );
        p.rect_filled(
            num_r,
            CornerRadius::same(9),
            if dark {
                Pal::alpha(Color32::WHITE, 0.08)
            } else {
                Pal::alpha(pal.ink, 0.05)
            },
        );
        p.rect_stroke(
            num_r,
            CornerRadius::same(9),
            Stroke::new(1.0, pal.pill_line),
            StrokeKind::Inside,
        );
        let mut num = std::mem::take(&mut state.tag_text);
        let num_resp = ui.put(
            num_r,
            egui::TextEdit::singleline(&mut num)
                .id(ui.make_persistent_id("fx_studio_num_input"))
                .frame(egui::Frame::NONE)
                .desired_width(num_w)
                .margin(Margin::symmetric(9, 6))
                .font(FontId::proportional(12.0))
                .text_color(pal.ink)
                .align(Align2::LEFT_CENTER)
                .hint_text(
                    egui::RichText::new("1")
                        .color(pal.muted)
                        .font(FontId::proportional(12.0)),
                ),
        );
        if num_resp.has_focus() {
            p.rect_stroke(
                num_r,
                CornerRadius::same(9),
                Stroke::new(1.4, pal.a),
                StrokeKind::Inside,
            );
        }
        if num_resp.changed() {
            state.chem_beat_at = now_secs(ctx);
        }
        state.tag_text = num;
    }

    if hit_button(ui, cancel_r, &p, pal, "取消", false, false, false, false) {
        return StudioOutcome::Close;
    }
    let submit_clicked = hit_button(
        ui,
        ins_r,
        &p,
        pal,
        insert_label,
        false,
        true,
        !can_insert,
        false,
    );
    if can_insert && (submit_clicked || submit_key || sym_clicked.is_some() && false) {
        let tag = if chem {
            state.chem_num
        } else {
            state.block_num
        };
        let tag_s = if tag {
            let t = state.tag_text.trim();
            Some(if t.is_empty() { "1" } else { t })
        } else {
            None
        };
        outcome = if chem {
            StudioOutcome::Chem(crate::render::chem_markdown_block(tex_trim, tag_s))
        } else {
            StudioOutcome::Block(formula_markdown_block(tex_trim, tag_s))
        };
    }
    outcome
}

fn ribbon_pill(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    p: &egui::Painter,
    pal: &Pal,
    accent: Color32,
    label: &str,
    active: bool,
) -> bool {
    // 参考页 `.fx-cat`：高 27 / 左右 10 / 圆角 9 / 11.5 粗体 + 9.5 计数胶囊；
    // 选中态为 #6366f1 → #8b5cf6 渐变、白字、顶部内高光，悬停为 card 70% + 主色字。
    let (main, count) = match label.rsplit_once(' ') {
        Some((a, b)) if !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => (a, Some(b)),
        _ => (label, None),
    };
    let font = bold(11.5);
    let main_w = text_w(p, main, font.clone());
    let cnt_w = count.map(|c| text_w(p, c, bold(9.5)) + 10.0).unwrap_or(0.0);
    let bw = main_w + if count.is_some() { 5.0 + cnt_w } else { 0.0 } + 20.0;
    let r = Rect::from_min_size(ui.cursor().min, Vec2::new(bw, 25.0));
    let resp = ui.allocate_rect(r, Sense::click());
    let ht = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.16);
    if active {
        paint_gradient_rounded(
            p,
            r,
            9,
            Color32::from_rgb(99, 102, 241),
            Color32::from_rgb(139, 92, 246),
        );
        // inset 0 1px 0 rgba(255,255,255,.24)
        p.line_segment(
            [
                Pos2::new(r.left() + 9.0, r.top() + 1.0),
                Pos2::new(r.right() - 9.0, r.top() + 1.0),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(60)),
        );
    } else if ht > 0.0 {
        p.rect_filled(r, CornerRadius::same(9), Pal::alpha(pal.card, 0.70 * ht));
    }
    let fg = if active {
        Color32::WHITE
    } else {
        lerp_color(pal.ink_soft, accent, ht)
    };
    let text_x = r.left() + 10.0;
    p.text(
        Pos2::new(text_x, r.center().y),
        Align2::LEFT_CENTER,
        main,
        font,
        fg,
    );
    if let Some(cnt) = count {
        let cr = Rect::from_center_size(
            Pos2::new(text_x + main_w + 5.0 + cnt_w * 0.5, r.center().y),
            Vec2::new(cnt_w, 15.0),
        );
        p.rect_filled(
            cr,
            CornerRadius::same(8),
            if active {
                Color32::from_white_alpha(51)
            } else {
                Pal::alpha(pal.ink, 0.06)
            },
        );
        p.text(
            cr.center(),
            Align2::CENTER_CENTER,
            cnt,
            bold(9.5),
            if active {
                Color32::from_white_alpha(230)
            } else {
                pal.muted
            },
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn ribbon_pill_w(p: &egui::Painter, label: &str) -> f32 {
    let (main, count) = match label.rsplit_once(' ') {
        Some((a, b)) if !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => (a, Some(b)),
        _ => (label, None),
    };
    let main_w = text_w(p, main, bold(11.5));
    let cnt_w = count.map(|c| text_w(p, c, bold(9.5)) + 10.0).unwrap_or(0.0);
    main_w + if count.is_some() { 5.0 + cnt_w } else { 0.0 } + 20.0
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn tpl_pill(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    p: &egui::Painter,
    pal: &Pal,
    accent: Color32,
    icon: &str,
    name: &str,
    active: bool,
    chem: bool,
    note: &str,
    fixed_w: Option<f32>,
) -> bool {
    let icon_w = if chem { 30.0 } else { 21.0 };
    let icon_h = if chem { 24.0 } else { 21.0 };
    let label_font = bold(11.0);
    let natural_w = 7.0 + icon_w + 6.0 + text_w(p, name, label_font.clone()) + 10.0;
    let bw = fixed_w.unwrap_or(natural_w).max(1.0);
    // 网格六列在窄窗口里会把药丸压窄：名称按可用宽度截断并保留省略号，
    // 悬停时用 tooltip 展示完整名称，避免文字画出药丸盖住右边相邻模板。
    let label_avail = (bw - (7.0 + icon_w + 6.0 + 10.0)).max(0.0);
    let label = if fixed_w.is_some() && text_w(p, name, label_font.clone()) > label_avail {
        elide_text_to_width(p, name, label_font.clone(), label_avail)
    } else {
        name.to_string()
    };
    let r = Rect::from_min_size(ui.cursor().min + Vec2::new(0.0, 2.0), Vec2::new(bw, 25.0));
    let resp = ui.allocate_rect(r.expand2(Vec2::new(0.0, 2.0)), Sense::click());
    let ht = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.14);
    let bg = if active {
        Pal::alpha(accent, 0.11)
    } else if ht > 0.0 {
        lerp_color(pal.pill, pal.hover_bg, ht)
    } else {
        pal.pill
    };
    let stroke = if active {
        Pal::alpha(accent, 0.55)
    } else if ht > 0.0 {
        pal.line_strong
    } else {
        pal.pill_line
    };
    p.rect_filled(r, CornerRadius::same(9), bg);
    p.rect_stroke(
        r,
        CornerRadius::same(9),
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    let icon_r = Rect::from_min_size(
        Pos2::new(r.left() + 7.0, r.center().y - icon_h * 0.5),
        Vec2::new(icon_w, icon_h),
    );
    p.rect_filled(
        icon_r,
        CornerRadius::same(6),
        if active {
            Pal::alpha(accent, 0.18)
        } else {
            Pal::alpha(accent, 0.10)
        },
    );
    let fs = if chem { 9.5 } else { 10.0 };
    p.text(
        icon_r.center(),
        Align2::CENTER_CENTER,
        icon,
        bold(fs),
        accent,
    );
    p.text(
        Pos2::new(icon_r.right() + 6.0, r.center().y),
        Align2::LEFT_CENTER,
        &label,
        label_font,
        if active { accent } else { pal.ink_soft },
    );
    let clicked = resp
        .clone()
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked();
    if resp.hovered() && (!note.is_empty() || label != name) {
        let tip = if label != name {
            if note.is_empty() {
                name.to_string()
            } else {
                format!("{name}\n{note}")
            }
        } else {
            note.to_string()
        };
        resp.on_hover_text(tip);
    }
    clicked
}

/// 把文本按像素宽度截断并补省略号（用于六列模板网格的窄药丸）。
fn elide_text_to_width(p: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    if max_w <= 0.0 {
        return String::new();
    }
    let ellipsis = "…";
    if text_w(p, ellipsis, font.clone()) > max_w {
        return String::new();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let candidate = format!("{out}{ch}{ellipsis}");
        if text_w(p, &candidate, font.clone()) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push_str(ellipsis);
    out
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn scroll_strip(
    ui: &mut egui::Ui,
    rect: Rect,
    max_h: f32,
    id_salt: egui::Id,
    add: impl FnOnce(&mut egui::Ui),
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        egui::ScrollArea::horizontal()
            .id_salt(id_salt)
            .max_height(max_h)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, add);
    });
}

/// 径向柔光（中心纯色 → 边缘透明），用于预览栏 `::before/::after` 的
/// primary / primary-2 两团氛围光。调用方应传入已按面板裁剪的 `Painter`。
fn paint_radial_glow(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    if radius <= 0.0 || color.a() == 0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    let segs = 32u32;
    let center_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), color.a());
    let rim = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    mesh.colored_vertex(center, center_col);
    for i in 0..=segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + Vec2::new(a.cos() * radius, a.sin() * radius), rim);
    }
    for i in 0..segs {
        mesh.add_triangle(0, i + 1, i + 2);
    }
    painter.add(mesh);
}

/// 舞台边缘椭圆渐隐（`transparent 38%` → `card 64%` 100%）。
fn paint_stage_vignette(painter: &egui::Painter, rect: Rect, color: Color32, max_alpha: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let n = 6usize;
    let mut mesh = egui::Mesh::default();
    for iy in 0..=n {
        let v = iy as f32 / n as f32 * 2.0 - 1.0;
        for ix in 0..=n {
            let u = ix as f32 / n as f32 * 2.0 - 1.0;
            let d = (u * u + v * v).sqrt() / std::f32::consts::SQRT_2;
            let t = ((d - 0.36) / 0.64).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            let pos = Pos2::new(
                rect.left() + rect.width() * (ix as f32 / n as f32),
                rect.top() + rect.height() * (iy as f32 / n as f32),
            );
            mesh.colored_vertex(
                pos,
                Color32::from_rgba_unmultiplied(
                    color.r(),
                    color.g(),
                    color.b(),
                    (max_alpha * t * 255.0).round().clamp(0.0, 255.0) as u8,
                ),
            );
        }
    }
    let row = (n + 1) as u32;
    for iy in 0..n as u32 {
        for ix in 0..n as u32 {
            let a = iy * row + ix;
            let b = a + 1;
            let c = a + row;
            let dd = c + 1;
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, dd, c);
        }
    }
    painter.add(mesh);
}

/// 圆角虚线描边（egui 无原生虚线，沿四边直线段手绘短划）。
fn paint_dashed_round_rect(painter: &egui::Painter, rect: Rect, radius: f32, stroke: Stroke) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let dash = 4.0_f32;
    let gap = 3.0_f32;
    let draw_run = |a: Pos2, b: Pos2| {
        let total = (b - a).length();
        if total <= 0.01 {
            return;
        }
        let dir = (b - a) / total;
        let mut d = 0.0;
        while d < total {
            let e = (d + dash).min(total);
            painter.line_segment([a + dir * d, a + dir * e], stroke);
            d += dash + gap;
        }
    };
    let l = rect.left() + r;
    let rr = rect.right() - r;
    let t = rect.top();
    let bb = rect.bottom();
    draw_run(Pos2::new(l, t), Pos2::new(rr, t));
    draw_run(Pos2::new(l, bb), Pos2::new(rr, bb));
    let tt = rect.top() + r;
    let b2 = rect.bottom() - r;
    draw_run(Pos2::new(rect.left(), tt), Pos2::new(rect.left(), b2));
    draw_run(Pos2::new(rect.right(), tt), Pos2::new(rect.right(), b2));
    // 四角圆弧短划
    let corners = [
        (
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            0.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.right() - r, rect.top() + r),
            1.5 * std::f32::consts::PI,
            0.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.right() - r, rect.bottom() - r),
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.left() + r, rect.bottom() - r),
            0.5 * std::f32::consts::PI,
            0.5 * std::f32::consts::PI,
        ),
    ];
    for (c, a0, span) in corners {
        let n = 2;
        for k in 0..n {
            let s0 = a0 + span * k as f32 / n as f32;
            let s1 = a0 + span * ((k as f32 + 0.62) / n as f32);
            let p0 = c + Vec2::new(s0.cos() * r, s0.sin() * r);
            let p1 = c + Vec2::new(s1.cos() * r, s1.sin() * r);
            painter.line_segment([p0, p1], stroke);
        }
    }
}

/// CSS `cubic-bezier(.22,1,.36,1)` 风格的 ease-out-back（轻微过冲）。
fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158_f32;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

fn now_secs(ctx: &egui::Context) -> f64 {
    ctx.input(|i| i.time)
}

fn lerp_color_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
