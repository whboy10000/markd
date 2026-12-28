//! 化学式原生渲染器（对齐参考页 `renderChem` / `chem-style`）。
//!
//! 参考页的化学弹窗与文档化学块不使用通用 MathJax/MathML，而是一套专用排版：
//! 元素与上下标用衬线体、电荷/气体/沉淀独立配色、反应箭头的条件做成居中胶囊
//! 浮在箭头上下、热效应 `ΔH` 做成独立圆角徽章。这里用 egui 2D 画布按同一套
//! 规则逐项排布（不经过 RaTeX），尺寸、间距与配色规则逐条对应参考 CSS。
//!
//! 坐标约定：布局过程中基线为 `y = 0`，流程从 `x = 0` 开始向右推进；
//! 条件胶囊允许溢出流程宽度（参考页用 `position:absolute`），因此布局同时
//! 记录「流程宽度」与「视觉包围盒」，调用方分别用于卡片宽度和对齐。

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Galley, Painter, Pos2, Rect, Stroke,
    StrokeKind, Vec2,
};

use crate::studio::normalize_chem;

/// 化学渲染配色。由主题色推导出参考 CSS 里的派生色（条件胶囊、焓变徽章等）。
#[derive(Clone, Copy, Debug)]
pub struct ChemPalette {
    pub dark: bool,
    pub ink: Color32,
    pub ink_soft: Color32,
    pub muted: Color32,
    pub primary: Color32,
    pub primary_2: Color32,
    pub card: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub val_neg: Color32,
    pub val_pos: Color32,
    pub cond_bg: Color32,
    pub cond_line: Color32,
    pub cond_ink: Color32,
    pub enthalpy_bg: Color32,
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), 255)
}

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

impl ChemPalette {
    /// 按参考 CSS 的 `color-mix` 规则从主题令牌派生全部化学色。
    pub fn new(
        dark: bool,
        ink: Color32,
        ink_soft: Color32,
        muted: Color32,
        primary: Color32,
        primary_2: Color32,
        card: Color32,
        line: Color32,
        line_strong: Color32,
    ) -> Self {
        // 条件胶囊与反应箭头/↑↓ 共用同一主题强调色：底与描边只是它的
        // 低透明度/浅混合，文字直接用 primary，避免蓝、靛、青几种色调混用。
        let (cond_bg, cond_line, cond_ink) = if dark {
            (
                alpha(primary, 0.18),
                alpha(primary, 0.42),
                primary,
            )
        } else {
            (
                mix(card, primary, 0.10),
                alpha(primary, 0.28),
                primary,
            )
        };
        Self {
            dark,
            ink,
            ink_soft,
            muted,
            primary,
            primary_2,
            card,
            line,
            line_strong,
            val_neg: if dark {
                Color32::from_rgb(0x2d, 0xd4, 0xbf)
            } else {
                Color32::from_rgb(0x0d, 0x94, 0x88)
            },
            val_pos: if dark {
                Color32::from_rgb(0xfb, 0xbf, 0x24)
            } else {
                Color32::from_rgb(0xd9, 0x77, 0x06)
            },
            cond_bg,
            cond_line,
            cond_ink,
            enthalpy_bg: mix(card, primary, 0.055),
        }
    }

    /// 文档化学块：沿用应用主题令牌，尽量贴近参考页的派生色。
    pub fn from_theme(theme: &markd_core_theme::theme::Theme) -> Self {
        let dark = theme.kind.is_dark();
        let card = if dark {
            Color32::from_rgb(0x16, 0x1c, 0x2f)
        } else {
            Color32::WHITE
        };
        Self::new(
            dark,
            theme.text,
            theme.dim,
            theme.dim,
            theme.accent,
            mix(theme.accent, Color32::from_rgb(0xa7, 0x8b, 0xfa), 0.55),
            card,
            theme.border,
            theme.border,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKind {
    Right,
    Rev,
    Left,
}

/// 已排版的绘制指令（坐标为布局坐标：基线 y=0，流程起点 x=0）。
#[derive(Clone)]
pub enum ChemOp {
    Text {
        pos: Pos2,
        galley: Arc<Galley>,
    },
    Rect {
        rect: Rect,
        radius: f32,
        fill: Color32,
        stroke: Option<Stroke>,
    },
    Arrow {
        center: Pos2,
        len: f32,
        stroke_w: f32,
        kind: ArrowKind,
        color: Color32,
    },
}

/// 一次化学式排版的结果。
#[derive(Clone)]
pub struct ChemLayout {
    /// 参与横向排版的流程宽度（不含条件胶囊的绝对定位溢出）。
    pub flow_width: f32,
    /// 视觉包围盒（含上下条件胶囊），基线坐标系。
    pub bounds: Rect,
    /// 排版使用的基准字号。
    pub base_size: f32,
    /// 文本行盒中心相对基线的 y（参考页 vertical-align:middle 之后箭头中心与之重合）。
    pub line_center_y: f32,
    pub ink: Color32,
    pub ops: Vec<ChemOp>,
}

/// 把逻辑坐标吸附到物理像素网格。文本字形吸附到整像素落点后，
/// 帧缓冲采样不会落在半像素上，避免化学式里的小字（上下标、条件胶囊、
/// 焓变徽章）出现发虚的双线性模糊。
fn snap_pixel(v: f32, pixels_per_point: f32) -> f32 {
    let ppp = pixels_per_point.max(0.1);
    (v * ppp).round() / ppp
}

/// 计算单条文本的绘制落点（物理像素对齐）。
fn text_draw_pos(pos: Pos2, delta: Vec2, pixels_per_point: f32) -> Pos2 {
    Pos2::new(
        snap_pixel(pos.x + delta.x, pixels_per_point),
        snap_pixel(pos.y + delta.y, pixels_per_point),
    )
}

impl ChemLayout {
    /// 按行盒中心水平居中到 `center` 绘制，返回视觉包围盒的绝对位置。
    pub fn paint_centered(&self, painter: &Painter, center: Pos2) -> Rect {
        let dx = center.x - self.flow_width * 0.5;
        let dy = center.y - self.line_center_y;
        let delta = Vec2::new(dx, dy);
        let ppp = painter.pixels_per_point();
        for op in &self.ops {
            match op {
                ChemOp::Text { pos, galley } => {
                    // 逐条文本对齐物理像素：排版推进量是小数，直接累加会让
                    // 后面的元素、下标落在半像素上而整片发虚。
                    painter.galley(text_draw_pos(*pos, delta, ppp), galley.clone(), self.ink);
                }
                ChemOp::Rect {
                    rect,
                    radius,
                    fill,
                    stroke,
                } => {
                    let r = rect.translate(delta);
                    painter.rect_filled(r, CornerRadius::from(*radius), *fill);
                    if let Some(s) = stroke {
                        painter.rect_stroke(r, CornerRadius::from(*radius), *s, StrokeKind::Inside);
                    }
                }
                ChemOp::Arrow {
                    center: c,
                    len,
                    stroke_w,
                    kind,
                    color,
                } => {
                    paint_arrow(painter, *c + delta, *len, *stroke_w, *kind, *color);
                }
            }
        }
        self.bounds.translate(delta)
    }
}

struct Fonts {
    serif: FontFamily,
    serif_bold: FontFamily,
    sans: FontFamily,
    sans_bold: FontFamily,
}

impl Fonts {
    fn new(ctx: &Context) -> Self {
        let exists = |name: &str| {
            let fam = FontFamily::Name(name.into());
            ctx.fonts_mut(|f| f.definitions().families.contains_key(&fam))
        };
        let pick = |preferred: &str| {
            if exists(preferred) {
                FontFamily::Name(preferred.into())
            } else {
                FontFamily::Proportional
            }
        };
        Self {
            serif: pick("markd-hr-song-times"),
            serif_bold: pick("markd-hb-song-times"),
            sans: FontFamily::Proportional,
            sans_bold: pick("markd-bold"),
        }
    }
}

fn text_galley(
    ctx: &Context,
    text: &str,
    font: FontFamily,
    size: f32,
    color: Color32,
    italic: bool,
) -> Arc<Galley> {
    // 所有文本字号统一取整：小数物理字号（如 10.85 / 17.5）在字体图集里
    // 会以非整数倍率栅格化，笔画发灰、边缘发毛，预览小字尤其明显。
    let size = size.round().max(9.0);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: FontId::new(size, font),
            color,
            italics: italic,
            ..Default::default()
        },
    );
    ctx.fonts_mut(|f| f.layout_job(job))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
    None,
    El,
    Num,
    Charge,
    Paren,
    Close,
    Dot,
    State,
    Txt,
}

struct ChemBuilder<'a> {
    ctx: &'a Context,
    pal: &'a ChemPalette,
    fonts: Fonts,
    s: Vec<char>,
    fs: f32,
    cond: bool,
    x: f32,
    ops: Vec<ChemOp>,
    bounds: Option<Rect>,
}

impl<'a> ChemBuilder<'a> {
    fn new(ctx: &'a Context, raw: &str, fs: f32, cond: bool, pal: &'a ChemPalette) -> Self {
        Self {
            ctx,
            pal,
            fonts: Fonts::new(ctx),
            s: normalize_chem(raw).chars().collect(),
            fs: fs.round().max(1.0),
            cond,
            x: 0.0,
            ops: Vec::new(),
            bounds: None,
        }
    }

    fn base_ink(&self) -> Color32 {
        if self.cond {
            self.pal.cond_ink
        } else {
            self.pal.ink
        }
    }

    fn add_rect(&mut self, rect: Rect, radius: f32, fill: Color32, stroke: Option<Stroke>) {
        self.union(rect);
        self.ops.push(ChemOp::Rect {
            rect,
            radius,
            fill,
            stroke,
        });
    }

    fn union(&mut self, r: Rect) {
        if r.width() < 0.0 || r.height() < 0.0 {
            return;
        }
        self.bounds = Some(match self.bounds {
            Some(b) => b.union(r),
            None => r,
        });
    }

    /// 在 `(self.x, baseline_y)` 处追加一段文本，返回文本宽度。
    fn push_text(
        &mut self,
        baseline_y: f32,
        text: &str,
        font: FontFamily,
        size: f32,
        color: Color32,
        italic: bool,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let galley = text_galley(self.ctx, text, font, size, color, italic);
        let w = galley.size().x;
        let ascent = galley.size().y * 0.78;
        let pos = Pos2::new(self.x, baseline_y - ascent);
        self.union(Rect::from_min_size(pos, galley.size()));
        self.ops.push(ChemOp::Text { pos, galley });
        self.x += w;
        w
    }

    /// 条件/嵌套布局：把 `layout` 的指令平移后并入当前绘制列表。
    fn append_layout(&mut self, layout: &ChemLayout, dx: f32, dy: f32) {
        let delta = Vec2::new(dx, dy);
        for op in &layout.ops {
            match op {
                ChemOp::Text { pos, galley } => {
                    let p = *pos + delta;
                    self.union(Rect::from_min_size(p, galley.size()));
                    self.ops.push(ChemOp::Text {
                        pos: p,
                        galley: galley.clone(),
                    });
                }
                ChemOp::Rect {
                    rect,
                    radius,
                    fill,
                    stroke,
                } => {
                    let r = rect.translate(delta);
                    self.union(r);
                    self.ops.push(ChemOp::Rect {
                        rect: r,
                        radius: *radius,
                        fill: *fill,
                        stroke: *stroke,
                    });
                }
                ChemOp::Arrow {
                    center,
                    len,
                    stroke_w,
                    kind,
                    color,
                } => {
                    let c = *center + delta;
                    self.union(Rect::from_center_size(c, Vec2::new(*len, *stroke_w * 4.0)));
                    self.ops.push(ChemOp::Arrow {
                        center: c,
                        len: *len,
                        stroke_w: *stroke_w,
                        kind: *kind,
                        color: *color,
                    });
                }
            }
        }
    }

    fn starts_with(&self, at: usize, pat: &str) -> bool {
        let mut k = at;
        for c in pat.chars() {
            if self.s.get(k) != Some(&c) {
                return false;
            }
            k += 1;
        }
        true
    }

    fn arrow_center_y(&self) -> f32 {
        -0.30 * self.fs
    }

    /// 解析 `[条件]`，最多两段；返回按出现顺序的条件文本。
    fn read_conds(&mut self, i: &mut usize) -> Vec<String> {
        let mut arr = Vec::new();
        while arr.len() < 2 {
            let save = *i;
            while *i < self.s.len() && self.s[*i].is_whitespace() {
                *i += 1;
            }
            if self.s.get(*i) == Some(&'[') {
                *i += 1;
                let st = *i;
                while *i < self.s.len() && self.s[*i] != ']' {
                    *i += 1;
                }
                let c: String = self.s[st..*i].iter().collect();
                if self.s.get(*i) == Some(&']') {
                    *i += 1;
                }
                arr.push(c.trim().to_string());
            } else {
                *i = save;
                break;
            }
        }
        arr
    }

    fn push_cond_pill(&mut self, cx: f32, center_y: f32, sub: &ChemLayout, cond_fs: f32) {
        let pad_x = 7.0;
        let pad_y = 2.0;
        let pill_w = sub.flow_width + pad_x * 2.0;
        let pill_h = cond_fs * 1.15 + pad_y * 2.0;
        let rect = Rect::from_center_size(Pos2::new(cx, center_y), Vec2::new(pill_w, pill_h));
        self.add_rect(
            rect,
            pill_h * 0.5,
            self.pal.cond_bg,
            Some(Stroke::new(1.0, self.pal.cond_line)),
        );
        // 条件内容在胶囊内居中（按流程宽度与行盒中心对齐）。
        let dx = cx - sub.flow_width * 0.5;
        let dy = center_y - sub.line_center_y;
        self.append_layout(sub, dx, dy);
    }

    fn push_arrow(&mut self, kind: ArrowKind, conds: &[String]) {
        let fs = self.fs;
        let cond_fs = (fs * 0.43).max(11.0).round();
        // 条件胶囊先排好，箭头长度要跟着条件宽度动态伸缩：
        // 无/短条件时保持约 2.15em 的长箭头；条件较长时自动加长，
        // 两侧各留出约 0.45em 的余量，避免胶囊比箭头还宽或贴边。
        let pill_pad_x = 7.0;
        let pills: Vec<(usize, ChemLayout)> = conds
            .iter()
            .enumerate()
            .filter_map(|(idx, cond)| {
                let t = cond.trim();
                if t.is_empty() {
                    None
                } else {
                    Some((idx, build_layout(self.ctx, t, cond_fs, true, self.pal)))
                }
            })
            .collect();
        let max_pill_w = pills
            .iter()
            .map(|(_, sub)| sub.flow_width + pill_pad_x * 2.0)
            .fold(0.0, f32::max);
        let base_len = fs * 2.15;
        let cond_len = if max_pill_w > 0.0 {
            max_pill_w + fs * 0.9
        } else {
            0.0
        };
        let len = base_len.max(cond_len);
        // 箭头两侧用对称的紧凑留白（旧版只在箭头后堆 1.04em，视觉上像箭头后断开一截）。
        let side = fs * 0.30;
        let cx = self.x + side + len * 0.5;
        let cy = self.arrow_center_y();
        // 条件胶囊贴近箭头横线上方/下方，但保留约 4px 的视觉间隙：
        // 既不会像旧版那样悬在半空，也不会和箭头的抗锯齿描边黏在一起。
        const COND_GAP: f32 = 4.0;

        // 先画条件胶囊与文字（参考页 z-index:1，位于箭头之上）。
        for (idx, sub) in &pills {
            let pill_h = cond_fs * 1.15 + 4.0;
            let pill_cy = if *idx == 0 {
                cy - COND_GAP - pill_h * 0.5
            } else {
                cy + COND_GAP + pill_h * 0.5
            };
            self.push_cond_pill(cx, pill_cy, sub, cond_fs);
        }

        let stroke_w = (fs * 0.072).max(1.8);
        self.ops.push(ChemOp::Arrow {
            center: Pos2::new(cx, cy),
            len,
            stroke_w,
            kind,
            color: self.pal.primary,
        });
        // 视觉包围盒覆盖箭头与条件胶囊。
        self.union(Rect::from_center_size(
            Pos2::new(cx, cy - 0.55 * fs),
            Vec2::new(len, fs * 1.1),
        ));
        self.x += side * 2.0 + len;
    }

    /// 解析热效应 `ΔH = ±数值 kJ/mol`，命中则原位推进并返回 true。
    fn try_enthalpy(&mut self, i: &mut usize) -> bool {
        if !(self.s.get(*i) == Some(&'Δ') && self.s.get(*i + 1) == Some(&'H')) {
            return false;
        }
        let start = *i + 2;
        let mut k = start;
        while self.s.get(k).is_some_and(|c| c.is_whitespace()) {
            k += 1;
        }
        if self.s.get(k) != Some(&'=') {
            return false;
        }
        k += 1;
        while self.s.get(k).is_some_and(|c| c.is_whitespace()) {
            k += 1;
        }
        let sign = if self.s.get(k) == Some(&'-') {
            k += 1;
            Some('-')
        } else if self.s.get(k) == Some(&'+') {
            k += 1;
            Some('+')
        } else {
            None
        };
        let num_start = k;
        while self.s.get(k).is_some_and(|c| c.is_ascii_digit()) {
            k += 1;
        }
        if self.s.get(k) == Some(&'.') {
            k += 1;
            while self.s.get(k).is_some_and(|c| c.is_ascii_digit()) {
                k += 1;
            }
        }
        if k == num_start {
            return false;
        }
        let num: String = self.s[num_start..k].iter().collect();
        while self.s.get(k).is_some_and(|c| c.is_whitespace()) {
            k += 1;
        }
        // kJ / mol（允许空白），或 kJ·mol⁻¹ / kJ·mol-1
        let mut matched = false;
        if self.starts_with(k, "kJ") {
            let mut p = k + 2;
            while self.s.get(p).is_some_and(|c| c.is_whitespace()) {
                p += 1;
            }
            if self.s.get(p) == Some(&'/') {
                p += 1;
                while self.s.get(p).is_some_and(|c| c.is_whitespace()) {
                    p += 1;
                }
                if self.starts_with(p, "mol") {
                    k = p + 3;
                    matched = true;
                }
            } else if self.s.get(p) == Some(&'·') {
                p += 1;
                if self.starts_with(p, "mol") {
                    p += 3;
                    let rest: String = self.s[p..].iter().take(4).collect();
                    let unit_len = if rest.starts_with("⁻¹") {
                        Some(2)
                    } else if rest.starts_with("-1") || rest.starts_with("−1") {
                        Some(2)
                    } else {
                        None
                    };
                    if let Some(l) = unit_len {
                        k = p + l;
                        matched = true;
                    }
                }
            }
        }
        if !matched {
            return false;
        }
        *i = k;

        let fs_b = (self.fs * 0.58).max(11.0).round();
        // 内联徽章：ΔH（粗斜体）=（muted） 数值（neg/pos/ink_soft）单位（.86em muted）
        let mut x = 0.0_f32;
        let mut ops = Vec::new();
        let mut inner_bounds: Option<Rect> = None;
        let put = |text: &str,
                   font: FontFamily,
                   size: f32,
                   color: Color32,
                   italic: bool,
                   x: &mut f32,
                   ops: &mut Vec<ChemOp>,
                   bounds: &mut Option<Rect>|
         -> f32 {
            if text.is_empty() {
                return 0.0;
            }
            let galley = text_galley(self.ctx, text, font, size, color, italic);
            let w = galley.size().x;
            let pos = Pos2::new(*x, -galley.size().y * 0.78);
            let r = Rect::from_min_size(pos, galley.size());
            *bounds = Some(match *bounds {
                Some(b) => b.union(r),
                None => r,
            });
            ops.push(ChemOp::Text {
                pos,
                galley: galley.clone(),
            });
            *x += w;
            w
        };
        put(
            "ΔH",
            self.fonts.serif_bold.clone(),
            fs_b,
            self.pal.ink,
            true,
            &mut x,
            &mut ops,
            &mut inner_bounds,
        );
        x += 0.32 * fs_b;
        put(
            "=",
            self.fonts.serif.clone(),
            fs_b,
            self.pal.muted,
            false,
            &mut x,
            &mut ops,
            &mut inner_bounds,
        );
        x += 0.32 * fs_b;
        let (val_color, sign_str) = match sign {
            Some('-') => (self.pal.val_neg, "−"),
            Some('+') => (self.pal.val_pos, "+"),
            _ => (self.pal.ink_soft, ""),
        };
        let val = format!("{sign_str}{num}");
        put(
            &val,
            self.fonts.serif_bold.clone(),
            fs_b,
            val_color,
            false,
            &mut x,
            &mut ops,
            &mut inner_bounds,
        );
        x += 0.32 * fs_b;
        put(
            "kJ/mol",
            self.fonts.sans_bold.clone(),
            (fs_b * 0.86).round().max(10.0),
            self.pal.muted,
            false,
            &mut x,
            &mut ops,
            &mut inner_bounds,
        );
        let inner = inner_bounds.unwrap_or(Rect::ZERO);
        let inner_w = x;
        let pad_x = 0.62 * fs_b;
        let badge_w = inner_w + 2.0 * pad_x;
        let badge_h = inner.height() + 0.50 * fs_b;
        let outer_x = self.x + 0.8 * self.fs;
        let badge_top = -0.30 * self.fs - badge_h * 0.5;
        let badge = Rect::from_min_size(Pos2::new(outer_x, badge_top), Vec2::new(badge_w, badge_h));
        self.add_rect(
            badge,
            10.0,
            self.pal.enthalpy_bg,
            Some(Stroke::new(1.0, self.pal.line_strong)),
        );
        // 内容以自身包围盒中心对齐到胶囊中心。
        let dx = badge.center().x - inner.center().x;
        let dy = badge.center().y - inner.center().y;
        for op in ops {
            if let ChemOp::Text { pos, galley } = op {
                let p = Pos2::new(pos.x + dx, pos.y + dy);
                self.union(Rect::from_min_size(p, galley.size()));
                self.ops.push(ChemOp::Text { pos: p, galley });
            }
        }
        self.x = outer_x + badge_w;
        true
    }

    /// 解析一个物种（参考页 `parseSpecies`）。
    fn parse_species(&mut self, i: &mut usize) {
        let mut at_start = true;
        let mut last = Last::None;
        while *i < self.s.len() {
            let ch = self.s[*i];
            if ch.is_whitespace() {
                break;
            }
            if self.starts_with(*i, "<=>")
                || self.starts_with(*i, "->")
                || self.starts_with(*i, "<-")
            {
                break;
            }
            if ch == 'Δ' && self.starts_with(*i, "ΔH") {
                break;
            }
            if ch == '↑' || ch == '↓' || ch == '[' {
                break;
            }
            if ch == '+' || ch == '-' {
                let prev = if *i > 0 { Some(self.s[*i - 1]) } else { None };
                let next = self.s.get(*i + 1).copied();
                let attached = prev.is_some_and(|p| !p.is_whitespace()) && last != Last::None;
                let boundary = next.is_none()
                    || next.is_some_and(|n| n.is_whitespace() || "+-↑↓)]".contains(n))
                    || self.starts_with(*i + 1, "->")
                    || self.starts_with(*i + 1, "<=>");
                if attached && boundary {
                    self.x += 0.04 * self.fs;
                    self.push_text(
                        0.0,
                        if ch == '-' { "−" } else { "+" },
                        self.fonts.serif_bold.clone(),
                        self.fs * 0.62,
                        self.pal.primary,
                        false,
                    );
                    *i += 1;
                    at_start = false;
                    last = Last::Charge;
                    continue;
                }
                break;
            }
            if ch == '(' {
                let rest: String = self.s[*i..].iter().take(5).collect();
                let state = ["(g)", "(l)", "(s)", "(aq)"]
                    .iter()
                    .find(|s| rest.starts_with(**s))
                    .copied();
                if let Some(st) = state {
                    self.x += 0.08 * self.fs;
                    let size = self.fs * 0.62;
                    let color = self.pal.muted;
                    self.push_text(0.0, st, self.fonts.serif.clone(), size, color, true);
                    *i += st.chars().count();
                    at_start = false;
                    last = Last::State;
                    continue;
                }
                let size = self.fs;
                let ink = self.base_ink();
                self.push_text(0.0, "(", self.fonts.serif.clone(), size, ink, false);
                *i += 1;
                at_start = false;
                last = Last::Paren;
                continue;
            }
            if ch == ')' {
                let ink = self.base_ink();
                self.push_text(0.0, ")", self.fonts.serif.clone(), self.fs, ink, false);
                *i += 1;
                at_start = false;
                last = Last::Close;
                continue;
            }
            if ch == '·' {
                self.x += 0.08 * self.fs;
                let ink = self.pal.ink_soft;
                self.push_text(0.0, "·", self.fonts.serif_bold.clone(), self.fs, ink, false);
                self.x += 0.08 * self.fs;
                *i += 1;
                at_start = true;
                last = Last::Dot;
                continue;
            }
            if ch == '^' {
                let mut k = *i + 1;
                let d0 = k;
                while self.s.get(k).is_some_and(|c| c.is_ascii_digit()) {
                    k += 1;
                }
                if let Some(sign @ ('+' | '-')) = self.s.get(k).copied() {
                    let digits: String = self.s[d0..k].iter().collect();
                    let txt = format!("{digits}{}", if sign == '-' { "−" } else { "+" });
                    self.x += 0.04 * self.fs;
                    self.push_text(
                        -0.60 * self.fs,
                        &txt,
                        self.fonts.serif_bold.clone(),
                        self.fs * 0.62,
                        self.pal.primary,
                        false,
                    );
                    *i = k + 1;
                    at_start = false;
                    last = Last::Charge;
                    continue;
                }
                let ink = self.base_ink();
                self.push_text(
                    0.0,
                    "^",
                    self.fonts.sans.clone(),
                    self.fs * 0.78,
                    ink,
                    false,
                );
                *i += 1;
                continue;
            }
            if ch.is_ascii_digit() {
                let mut j = *i;
                while self.s.get(j).is_some_and(|c| c.is_ascii_digit()) {
                    j += 1;
                }
                let num: String = self.s[*i..j].iter().collect();
                if at_start {
                    self.x += 0.02 * self.fs;
                    let ink = self.base_ink();
                    self.push_text(0.0, &num, self.fonts.serif.clone(), self.fs, ink, false);
                } else {
                    self.x += 0.015 * self.fs;
                    self.push_text(
                        0.22 * self.fs,
                        &num,
                        self.fonts.serif.clone(),
                        self.fs * 0.62,
                        self.base_ink(),
                        false,
                    );
                }
                *i = j;
                at_start = false;
                last = Last::Num;
                continue;
            }
            if ch.is_ascii_alphabetic() {
                if ch == 'e' {
                    let ink = self.base_ink();
                    self.push_text(0.0, "e", self.fonts.serif.clone(), self.fs, ink, true);
                    *i += 1;
                    at_start = false;
                    last = Last::El;
                    continue;
                }
                if ch.is_ascii_uppercase() {
                    let mut sym = String::new();
                    sym.push(ch);
                    let mut j = *i + 1;
                    if self.s.get(j).is_some_and(|c| c.is_ascii_lowercase()) {
                        sym.push(self.s[j]);
                        j += 1;
                    }
                    let ink = self.base_ink();
                    let font = if self.cond {
                        self.fonts.serif_bold.clone()
                    } else {
                        self.fonts.serif.clone()
                    };
                    self.push_text(0.0, &sym, font, self.fs, ink, false);
                    *i = j;
                    at_start = false;
                    last = Last::El;
                    continue;
                }
                let txt = ch.to_string();
                let ink = self.base_ink();
                let (font, size) = if self.cond {
                    (self.fonts.sans_bold.clone(), self.fs)
                } else {
                    (self.fonts.sans.clone(), self.fs * 0.78)
                };
                self.push_text(0.0, &txt, font, size, ink, false);
                *i += 1;
                at_start = false;
                last = Last::Txt;
                continue;
            }
            break;
        }
    }

    fn build(mut self) -> ChemLayout {
        let fs = self.fs;
        let mut i = 0;
        while i < self.s.len() {
            let ch = self.s[i];
            if ch.is_whitespace() {
                if self.cond {
                    self.x += 0.32 * fs;
                }
                i += 1;
                continue;
            }
            if ch == 'Δ' && self.starts_with(i, "ΔH") && self.try_enthalpy(&mut i) {
                continue;
            }
            if self.starts_with(i, "<=>") {
                i += 3;
                let conds = self.read_conds(&mut i);
                self.push_arrow(ArrowKind::Rev, &conds);
                continue;
            }
            if self.starts_with(i, "->") {
                i += 2;
                let conds = self.read_conds(&mut i);
                self.push_arrow(ArrowKind::Right, &conds);
                continue;
            }
            if self.starts_with(i, "<-") {
                i += 2;
                let conds = self.read_conds(&mut i);
                self.push_arrow(ArrowKind::Left, &conds);
                continue;
            }
            if ch == '+' {
                self.x += 0.27 * fs;
                let txt = "+";
                self.push_text(
                    0.0,
                    txt,
                    self.fonts.serif.clone(),
                    fs * 0.96,
                    self.pal.ink_soft,
                    false,
                );
                self.x += 0.27 * fs;
                i += 1;
                continue;
            }
            if ch == '=' {
                self.x += 0.22 * fs;
                self.push_text(
                    0.0,
                    "=",
                    self.fonts.serif.clone(),
                    fs,
                    self.pal.ink_soft,
                    false,
                );
                self.x += 0.22 * fs;
                i += 1;
                continue;
            }
            if ch == '↑' {
                self.x += 0.06 * fs;
                self.push_text(
                    0.0,
                    "↑",
                    self.fonts.serif_bold.clone(),
                    fs * 0.94,
                    self.pal.primary,
                    false,
                );
                i += 1;
                continue;
            }
            if ch == '↓' {
                self.x += 0.06 * fs;
                self.push_text(
                    0.0,
                    "↓",
                    self.fonts.serif_bold.clone(),
                    fs * 0.94,
                    self.pal.primary,
                    false,
                );
                i += 1;
                continue;
            }
            if ch == 'Δ' {
                let ink = self.base_ink();
                self.push_text(0.0, "Δ", self.fonts.serif.clone(), fs, ink, false);
                i += 1;
                continue;
            }
            let before = i;
            self.parse_species(&mut i);
            if i == before {
                let chs = ch.to_string();
                let ink = self.base_ink();
                let (font, size) = if self.cond {
                    (self.fonts.sans_bold.clone(), fs)
                } else {
                    (self.fonts.sans.clone(), fs * 0.78)
                };
                self.push_text(0.0, &chs, font, size, ink, false);
                i += 1;
            }
        }

        let flow_width = self.x;
        let bounds = self
            .bounds
            .unwrap_or_else(|| Rect::from_min_size(Pos2::ZERO, Vec2::new(flow_width, fs * 1.35)));
        ChemLayout {
            flow_width,
            bounds,
            base_size: fs,
            line_center_y: -0.30 * fs,
            ink: self.pal.ink,
            ops: self.ops,
        }
    }
}

fn build_layout(ctx: &Context, raw: &str, fs: f32, cond: bool, pal: &ChemPalette) -> ChemLayout {
    ChemBuilder::new(ctx, raw, fs, cond, pal).build()
}

/// 多行化学式的每一行独立排版后按视觉包围盒纵向堆叠：
/// 条件胶囊也参与行高计算，避免第二行的条件与上一行文字重叠。
fn shifted_ops(dst: &mut Vec<ChemOp>, src: &[ChemOp], delta: Vec2) {
    for op in src {
        match op {
            ChemOp::Text { pos, galley } => dst.push(ChemOp::Text {
                pos: *pos + delta,
                galley: galley.clone(),
            }),
            ChemOp::Rect {
                rect,
                radius,
                fill,
                stroke,
            } => dst.push(ChemOp::Rect {
                rect: rect.translate(delta),
                radius: *radius,
                fill: *fill,
                stroke: *stroke,
            }),
            ChemOp::Arrow {
                center,
                len,
                stroke_w,
                kind,
                color,
            } => dst.push(ChemOp::Arrow {
                center: *center + delta,
                len: *len,
                stroke_w: *stroke_w,
                kind: *kind,
                color: *color,
            }),
        }
    }
}

/// 把化学式排版成原生绘制布局；`base_size` 是 `.chem-mtx` 字号。
/// 源码里的换行会按行拆开，逐行排版后纵向堆叠。
pub fn chem_layout(ctx: &Context, raw: &str, base_size: f32, pal: &ChemPalette) -> ChemLayout {
    let norm = normalize_chem(raw);
    let mut lines = norm
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let Some(first_line) = lines.next() else {
        return build_layout(ctx, raw, base_size, false, pal);
    };
    let first = build_layout(ctx, first_line, base_size, false, pal);
    let rest: Vec<&str> = lines.collect();
    if rest.is_empty() {
        return first;
    }
    let fs = base_size.round().max(1.0);
    let line_gap = (fs * 0.35).max(6.0);
    let mut flow_width = first.flow_width;
    let mut bounds = first.bounds;
    let mut ops = first.ops.clone();
    let mut prev_bottom = first.bounds.bottom();
    for line in rest {
        let l = build_layout(ctx, line, fs, false, pal);
        let dy = prev_bottom + line_gap - l.bounds.top();
        let delta = Vec2::new(0.0, dy);
        shifted_ops(&mut ops, &l.ops, delta);
        let shifted_bounds = l.bounds.translate(delta);
        bounds = bounds.union(shifted_bounds);
        prev_bottom = shifted_bounds.bottom();
        flow_width = flow_width.max(l.flow_width);
    }
    ChemLayout {
        flow_width,
        bounds,
        base_size: fs,
        // 多行块按整体视觉包围盒居中，避免带条件胶囊的首行把整块顶偏。
        line_center_y: bounds.center().y,
        ink: pal.ink,
        ops,
    }
}

/// 参考页 `sizeOf`：按归一化后的最长单行长度选预览字号。
pub fn chem_preview_font_size(raw: &str) -> f32 {
    let norm = normalize_chem(raw);
    let len = norm
        .lines()
        .map(|line| line.trim().chars().count())
        .max()
        .unwrap_or(0);
    if len <= 24 {
        26.0
    } else if len <= 34 {
        23.0
    } else if len <= 42 {
        20.0
    } else {
        17.0
    }
}

fn paint_arrow(painter: &Painter, center: Pos2, len: f32, w: f32, kind: ArrowKind, color: Color32) {
    let head = (len * 0.16).clamp(4.5, 8.5);
    let head_dy = head * 0.76;
    let stroke = Stroke::new(w, color);
    let half = len * 0.5;
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], stroke);
    match kind {
        ArrowKind::Right => {
            let y = center.y;
            let l = center.x - half;
            let r = center.x + half;
            line(Pos2::new(l, y), Pos2::new(r, y));
            line(Pos2::new(r - head, y - head_dy), Pos2::new(r, y));
            line(Pos2::new(r - head, y + head_dy), Pos2::new(r, y));
        }
        ArrowKind::Left => {
            let y = center.y;
            let l = center.x - half;
            let r = center.x + half;
            line(Pos2::new(r, y), Pos2::new(l, y));
            line(Pos2::new(l + head, y - head_dy), Pos2::new(l, y));
            line(Pos2::new(l + head, y + head_dy), Pos2::new(l, y));
        }
        ArrowKind::Rev => {
            // ⇌：上方半箭头向右、下方半箭头向左（参考页 1.2 倍横向缩放版本）。
            let gap = (len * 0.16).clamp(2.4, 4.2);
            let y_top = center.y - gap;
            let y_bot = center.y + gap;
            let l = center.x - half * 0.92;
            let r = center.x + half * 0.92;
            line(Pos2::new(l, y_top), Pos2::new(r, y_top));
            line(
                Pos2::new(r - head, y_top - head_dy * 0.8),
                Pos2::new(r, y_top),
            );
            line(
                Pos2::new(r - head, y_top + head_dy * 0.8),
                Pos2::new(r, y_top),
            );
            line(Pos2::new(r, y_bot), Pos2::new(l, y_bot));
            line(
                Pos2::new(l + head, y_bot - head_dy * 0.8),
                Pos2::new(l, y_bot),
            );
            line(
                Pos2::new(l + head, y_bot + head_dy * 0.8),
                Pos2::new(l, y_bot),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal() -> ChemPalette {
        ChemPalette::new(
            false,
            Color32::from_rgb(27, 34, 51),
            Color32::from_rgb(90, 100, 120),
            Color32::from_rgb(154, 163, 184),
            Color32::from_rgb(99, 102, 241),
            Color32::from_rgb(139, 92, 246),
            Color32::WHITE,
            Color32::from_rgba_unmultiplied(27, 34, 51, 26),
            Color32::from_rgba_unmultiplied(27, 34, 51, 43),
        )
    }

    fn ctx() -> Context {
        let ctx = Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |_| {});
        out.textures_delta.clear();
        ctx
    }

    fn texts(l: &ChemLayout) -> Vec<String> {
        l.ops
            .iter()
            .filter_map(|op| match op {
                ChemOp::Text { galley, .. } => Some(galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn condition_arrow_renders_pill_and_no_raw_syntax() {
        let ctx = ctx();
        let l = chem_layout(&ctx, "2H2 + O2 ->[点燃] 2H2O", 26.0, &pal());
        let t = texts(&l);
        assert!(
            t.iter().any(|s| s == "点") && t.iter().any(|s| s == "燃"),
            "条件文字应进入独立渲染项：{t:?}"
        );
        assert!(
            !t.iter().any(|s| s.contains("->")),
            "源码箭头不应露出：{t:?}"
        );
        assert!(l.ops.iter().any(|op| matches!(
            op,
            ChemOp::Arrow {
                kind: ArrowKind::Right,
                ..
            }
        )));
        let pills: Vec<_> = l
            .ops
            .iter()
            .filter(|op| matches!(op, ChemOp::Rect { fill, .. } if *fill == pal().cond_bg))
            .collect();
        assert_eq!(pills.len(), 1, "点燃条件应画一枚胶囊底");
        // 文本必须按各自字宽依次推进（防止字符重叠堆在一起）。
        let text_ops: Vec<(String, f32)> = l
            .ops
            .iter()
            .filter_map(|op| match op {
                ChemOp::Text { pos, galley } => Some((galley.text().to_string(), pos.x)),
                _ => None,
            })
            .collect();
        let px = |t: &str| {
            text_ops
                .iter()
                .find(|(s, _)| s == t)
                .map(|(_, x)| *x)
                .unwrap()
        };
        assert!(
            px("H") - px("2") > 10.0,
            "2 与 H 必须按字宽分开：{text_ops:?}"
        );
        assert!(
            px("点") > 100.0 && px("燃") - px("点") > 5.0,
            "条件文字不得重叠：{text_ops:?}"
        );
        assert!(l.flow_width > 220.0, "整条反应式应有正常流程宽度");
        assert!(
            l.bounds.top() < -20.0,
            "视觉包围盒须包含顶部条件胶囊，避免文档块裁掉半截：{:?}",
            l.bounds
        );
        // 箭头应比旧版 0.92em 明显更长。
        let arrow = l
            .ops
            .iter()
            .find_map(|o| match o {
                ChemOp::Arrow { center, len, .. } => Some((*center, *len)),
                _ => None,
            })
            .expect("应绘制横向箭头");
        assert!(
            arrow.1 >= 26.0 * 2.0,
            "横向箭头应加长到约 2.15em，实际 {:?}",
            arrow.1
        );
        // 胶囊应位于箭头中心上方，并贴近横线留出小间隙（不悬空、不粘连）。
        if let Some(ChemOp::Rect { rect, .. }) = pills.first().copied() {
            let (center, _) = arrow;
            assert!(rect.center().y < center.y, "点燃条件应在箭头上方");
            assert!((rect.center().x - center.x).abs() < 0.6, "条件应居中于箭头");
            let gap = center.y - rect.bottom();
            assert!(
                (2.0..=6.0).contains(&gap),
                "条件胶囊与横线间距应适中（约 3px 视觉空隙），实际 {gap}"
            );
        } else {
            panic!("缺少条件胶囊");
        }
    }

    #[test]
    fn every_template_layouts_without_leaking_raw_markers() {
        let ctx = ctx();
        for t in crate::chem::CHEM_TEMPLATES {
            let l = chem_layout(&ctx, t.raw, 20.0, &pal());
            assert!(
                l.flow_width > 20.0,
                "模板「{}」布局宽度异常：{:.1}",
                t.name,
                l.flow_width
            );
            let texts = texts(&l);
            assert!(
                !texts.iter().any(|s| s.contains("->")
                    || s.contains("<=>")
                    || s.contains('[')
                    || s.contains(']')),
                "模板「{}」应隐藏箭头 / 条件源码标记，实际文本：{texts:?}",
                t.name
            );
            assert!(
                l.ops.iter().any(|op| matches!(
                    op,
                    ChemOp::Arrow {
                        kind: ArrowKind::Right | ArrowKind::Rev,
                        ..
                    }
                )),
                "模板「{}」应绘制反应箭头",
                t.name
            );
        }
    }

    #[test]
    fn arrow_length_adapts_to_condition_width_and_gap_is_compact() {
        let ctx = ctx();
        let fs = 20.0;
        let arrow_of = |l: &ChemLayout| -> (Pos2, f32) {
            l.ops
                .iter()
                .find_map(|o| match o {
                    ChemOp::Arrow { center, len, .. } => Some((*center, *len)),
                    _ => None,
                })
                .expect("应绘制横向箭头")
        };
        let no_cond = chem_layout(&ctx, "A -> B", fs, &pal());
        let tiny = chem_layout(&ctx, "A ->[Δ] B", fs, &pal());
        let short = chem_layout(&ctx, "A ->[heat] B", fs, &pal());
        let long = chem_layout(&ctx, "A ->[high temperature] B", fs, &pal());
        let (_, len_none) = arrow_of(&no_cond);
        let (_, len_tiny) = arrow_of(&tiny);
        let (center_short, len_short) = arrow_of(&short);
        let (center_long, len_long) = arrow_of(&long);

        assert!(
            len_none >= fs * 2.0,
            "无条件的箭头也应足够长：{len_none:.1}"
        );
        assert!(
            (len_tiny - len_none).abs() < 0.01,
            "很窄的条件不应把箭头撑开：{len_tiny:.1} vs {len_none:.1}"
        );
        assert!(
            len_short > len_none + 2.0,
            "条件胶囊比基础箭头宽时箭头应动态加长：{len_short:.1} vs {len_none:.1}"
        );
        assert!(
            len_long > len_short + 6.0,
            "更长的条件应让箭头继续增长：{len_long:.1} vs {len_short:.1}"
        );

        // 胶囊宽度必须完全落在箭头长度以内，并留出左右余量。
        for (layout, cond_text, center, len) in [
            (&short, "heat", center_short, len_short),
            (&long, "high temperature", center_long, len_long),
        ] {
            let pills: Vec<Rect> = layout
                .ops
                .iter()
                .filter_map(|op| match op {
                    ChemOp::Rect { rect, fill, .. } if *fill == pal().cond_bg => Some(*rect),
                    _ => None,
                })
                .collect();
            assert_eq!(pills.len(), 1, "{cond_text} 应画一枚条件胶囊");
            let pill = pills[0];
            let left = center.x - len * 0.5;
            let right = center.x + len * 0.5;
            assert!(
                pill.left() > left + 2.0 && pill.right() < right - 2.0,
                "{cond_text} 的条件胶囊应完全落在箭头内，pill={pill:?} arrow=[{left:.1},{right:.1}]"
            );
        }

        // 箭头右侧到下一个反应物的间距应紧凑，不能出现一大段空白。
        let next_x = no_cond
            .ops
            .iter()
            .filter_map(|op| match op {
                ChemOp::Text { pos, galley } if galley.text() == "B" => Some(pos.x),
                _ => None,
            })
            .next()
            .expect("应找到 B");
        let (center_none, len) = arrow_of(&no_cond);
        let gap = next_x - (center_none.x + len * 0.5);
        assert!(
            gap > fs * 0.15 && gap < fs * 0.55,
            "箭头后到 B 的间距应紧凑（约 0.45em），实际 {gap:.1}"
        );
    }

    #[test]
    fn reversible_and_left_arrows_use_distinct_kinds() {
        let ctx = ctx();
        let rev = chem_layout(&ctx, "N2 + 3H2 <=> 2NH3", 26.0, &pal());
        assert!(rev.ops.iter().any(|op| matches!(
            op,
            ChemOp::Arrow {
                kind: ArrowKind::Rev,
                ..
            }
        )));
        let left = chem_layout(&ctx, "A <- B", 26.0, &pal());
        assert!(left.ops.iter().any(|op| matches!(
            op,
            ChemOp::Arrow {
                kind: ArrowKind::Left,
                ..
            }
        )));
    }

    #[test]
    fn charges_gas_ppt_and_enthalpy_are_styled() {
        let ctx = ctx();
        let l = chem_layout(
            &ctx,
            "Ba^2+ + SO4^2- -> BaSO4↓  ΔH = -178.2 kJ/mol",
            26.0,
            &pal(),
        );
        let t = texts(&l);
        assert!(t.iter().any(|s| s == "2+"), "应解析出 2+ 电荷：{t:?}");
        assert!(t.iter().any(|s| s == "2−"), "应解析出 2− 电荷：{t:?}");
        assert!(t.iter().any(|s| s == "↓"), "应解析出沉淀箭头：{t:?}");
        assert!(t.iter().any(|s| s == "−178.2"), "应解析出焓变数值：{t:?}");
        assert!(t.iter().any(|s| s == "kJ/mol"), "应解析出焓变单位：{t:?}");
        // 负值用 teal（val_neg）；沉淀/气体箭头跟随主题强调色。
        let has_neg = l.ops.iter().any(|op| match op {
            ChemOp::Text { galley, .. } => galley.text() == "−178.2",
            _ => false,
        });
        assert!(has_neg);
        let colors: Vec<Color32> = l
            .ops
            .iter()
            .filter_map(|op| match op {
                ChemOp::Text { galley, .. } => galley.job.sections.first().map(|s| s.format.color),
                _ => None,
            })
            .collect();
        assert!(colors.contains(&pal().val_neg), "负焓变应使用 teal 色");
        assert!(
            colors.contains(&pal().primary),
            "沉淀/气体箭头应跟随主题强调色"
        );
    }

    #[test]
    fn reaction_arrows_up_down_and_condition_share_theme_accent() {
        let ctx = ctx();
        for kind in [
            markd_core_theme::theme::ThemeKind::Light,
            markd_core_theme::theme::ThemeKind::Dark,
        ] {
            let theme = markd_core_theme::theme::Theme::get(kind);
            let p = ChemPalette::from_theme(&theme);
            let l = chem_layout(&ctx, "CaCO3 ->[高温] CaO + CO2↑  BaSO4↓", 26.0, &p);
            let arrow_colors: Vec<Color32> = l
                .ops
                .iter()
                .filter_map(|op| match op {
                    ChemOp::Arrow { color, .. } => Some(*color),
                    _ => None,
                })
                .collect();
            assert!(!arrow_colors.is_empty(), "应绘制反应箭头");
            assert!(
                arrow_colors.iter().all(|c| *c == theme.accent),
                "{kind:?}: 反应箭头应统一跟随主题强调色，实际 {arrow_colors:?}"
            );
            let text_color = |needle: &str| -> Color32 {
                l.ops
                    .iter()
                    .find_map(|op| match op {
                        ChemOp::Text { galley, .. } if galley.text() == needle => galley
                            .job
                            .sections
                            .first()
                            .map(|s| s.format.color),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("找不到化学项「{needle}」"))
            };
            for mark in ["↑", "↓", "高", "温"] {
                assert_eq!(
                    text_color(mark),
                    theme.accent,
                    "{kind:?}: 「{mark}」应使用与箭头相同的主题强调色"
                );
            }
        }
    }

    #[test]
    fn multiline_chem_layout_stacks_formulas_on_separate_lines() {
        let ctx = ctx();
        let fs = 26.0;
        let p = pal();
        let one = chem_layout(&ctx, "CaCO3 ->[高温] CaO + CO2↑", fs, &p);
        let two = chem_layout(
            &ctx,
            "CaCO3 ->[高温] CaO + CO2↑\nCaCO3 ->[高温] CaO + CO2↑",
            fs,
            &p,
        );
        let arrows = |l: &ChemLayout| -> Vec<Pos2> {
            l.ops
                .iter()
                .filter_map(|op| match op {
                    ChemOp::Arrow { center, .. } => Some(*center),
                    _ => None,
                })
                .collect()
        };
        let single_arrows = arrows(&one);
        let multi_arrows = arrows(&two);
        assert_eq!(single_arrows.len(), 1);
        assert_eq!(multi_arrows.len(), 2, "两行化学式应各自绘制一条反应箭头");
        let vertical_step = (multi_arrows[1].y - multi_arrows[0].y).abs();
        assert!(
            vertical_step >= fs * 1.15,
            "第二行应另起一行排到首行下方，实际行距 {vertical_step:.1}"
        );
        assert!(
            (multi_arrows[1].x - multi_arrows[0].x).abs() < 0.01,
            "多行化学式应保持左对齐：{:?}",
            multi_arrows
        );
        assert!(
            (two.flow_width - one.flow_width).abs() < 0.01,
            "两行相同公式的流宽不应被横向拼成两倍：two={:.1} one={:.1}",
            two.flow_width,
            one.flow_width
        );
        assert!(
            two.bounds.height() > one.bounds.height() * 1.6,
            "多行布局的视觉高度应明显大于单行：two={:.1} one={:.1}",
            two.bounds.height(),
            one.bounds.height()
        );
        // 两行条件胶囊不能叠在上一行正文上。
        let pills: Vec<Rect> = two
            .ops
            .iter()
            .filter_map(|op| match op {
                ChemOp::Rect { rect, fill, .. } if *fill == p.cond_bg => Some(*rect),
                _ => None,
            })
            .collect();
        assert_eq!(pills.len(), 2);
        assert!(
            pills[0].bottom() + fs * 0.25 < pills[1].top(),
            "第二行条件胶囊应与第一行正文留出间距：{:?}",
            pills
        );
        // 字号按最长单行计算，不应因为写了两行就把两行都缩小一档。
        assert_eq!(
            chem_preview_font_size(
                "CaCO3 ->[高温] CaO + CO2↑\nCaCO3 ->[高温] CaO + CO2↑"
            ),
            26.0
        );
    }

    #[test]
    fn preview_font_size_matches_reference_length_classes() {
        assert_eq!(chem_preview_font_size("2H2 + O2 ->[点燃] 2H2O"), 26.0);
        assert_eq!(
            chem_preview_font_size("Ba^2+ + 2OH- + 2H+ + SO4^2- -> BaSO4↓ + 2H2O"),
            17.0
        );
        let long = "C6H12O6 + 6O2 ->[酶] 6CO2 + 6H2O  ΔH = -2803 kJ/mol";
        assert!(chem_preview_font_size(long) <= 23.0);
    }

    #[test]
    fn text_ops_use_integer_font_sizes_for_crisp_preview() {
        let ctx = ctx();
        for fs in [26.0_f32, 23.0, 20.0, 17.0, 17.5, 15.5] {
            let l = chem_layout(
                &ctx,
                "CO(g) + H2O(g) <=>[催化剂][Δ] CO2(g) + H2(g) ΔH = -41.2 kJ/mol",
                fs,
                &pal(),
            );
            for op in &l.ops {
                if let ChemOp::Text { galley, .. } = op {
                    for sec in &galley.job.sections {
                        let size = sec.format.font_id.size;
                        assert!(
                            (size - size.round()).abs() < 1e-4,
                            "文本字号应为整数，实际 {size}：{:?}",
                            galley.text()
                        );
                        assert!(size >= 9.0, "最小文本字号过小会发虚：{size}");
                    }
                }
            }
        }
    }

    #[test]
    fn text_draw_pos_snaps_to_physical_pixels() {
        let delta = Vec2::new(10.3, 20.7);
        let p2 = text_draw_pos(Pos2::new(0.13, 0.27), delta, 2.0);
        assert!((p2.x * 2.0 - (p2.x * 2.0).round()).abs() < 1e-4);
        assert!((p2.y * 2.0 - (p2.y * 2.0).round()).abs() < 1e-4);
        let p1 = text_draw_pos(Pos2::new(0.4, 0.6), delta, 1.0);
        assert_eq!(p1, Pos2::new(11.0, 21.0));
    }
}
