//! 行内代码芯片样式解析与绘制：1:1 对齐参考网页 `markdown-toolbar.html`
//! 的 `IC_PRESETS` / `icCustomVars`（浅色与深色两套配色）。

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Pos2, Rect, Stroke, Vec2};
use markd_core::ast::parse_hex_rgb;
use markd_core::inline_code::{
    InlineCodeBorder, InlineCodeCustom, InlineCodePreset, InlineCodeStyle,
};
use markd_core::theme::Theme;

/// 普通反引号样式的左右内边距：让芯片边框和代码文字、相邻正文之间
/// 都留出清晰可见的呼吸空间（默认 4px，排版时会在芯片前后各让出同样宽度）。
pub const PAD_X: f32 = 4.0;
/// 行内代码芯片边框与相邻正文之间的最小空隙：排版时在 `pad_x` 之外
/// 再预留这么多，避免芯片边框直接贴住前后汉字。
pub const GAP_X: f32 = 3.0;
/// 旧紧凑样式的上下内边距：贴着等宽字形自己的字身框再放 2px。
pub const PAD_Y: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CodeBg {
    Transparent,
    Solid(Color32),
    Gradient(Color32, Color32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeBorder {
    pub color: Color32,
    pub dashed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CodeShadow {
    None,
    /// 强调预设：`0 6px 14px -8px rgba(99,102,241,.72)`。
    Accent,
    /// 终端预设：`inset 0 1px 0 rgba(255,255,255,.09)`。
    InsetTop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeVisual {
    pub fg: Color32,
    pub bg: CodeBg,
    pub border: Option<CodeBorder>,
    pub radius: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub bold: bool,
    pub shadow: CodeShadow,
}

fn rgb(hex: &str) -> Color32 {
    let [r, g, b] = parse_hex_rgb(hex).unwrap_or([0, 0, 0]);
    Color32::from_rgb(r, g, b)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

thread_local! {
    /// 「高级 → 行内代码」设置的全局默认样式；由 app 每次应用配置时写入。
    /// 放在线程本地而不是 `Theme` 里，避免 core-theme 反向依赖 AST 造成 crate 循环。
    static INLINE_CODE_DEFAULT: std::cell::RefCell<InlineCodeStyle> =
        const { std::cell::RefCell::new(InlineCodeStyle::Legacy) };
}

/// 设置普通反引号行内代码的全局默认样式。
pub fn set_inline_code_default(style: InlineCodeStyle) {
    INLINE_CODE_DEFAULT.with(|slot| *slot.borrow_mut() = style);
}

/// 读取当前线程的全局默认行内代码样式。
pub fn inline_code_default_style() -> InlineCodeStyle {
    INLINE_CODE_DEFAULT.with(|slot| slot.borrow().clone())
}

/// 普通反引号行内代码跟随「高级 → 行内代码」配置的全局默认样式；
/// 显式写了 `data-ic-preset` / `style` 的芯片仍保留自己的样式。
pub fn effective_inline_code_style(style: &InlineCodeStyle) -> InlineCodeStyle {
    match style {
        InlineCodeStyle::Legacy => inline_code_default_style(),
        other => other.clone(),
    }
}

/// 解析一条样式到具体颜色与度量。
pub fn resolve_code_visual(theme: &Theme, style: &InlineCodeStyle) -> CodeVisual {
    let dark = theme.kind.is_dark();
    let style = effective_inline_code_style(style);
    match &style {
        InlineCodeStyle::Legacy => CodeVisual {
            fg: theme.inline_code_fg(),
            bg: CodeBg::Solid(theme.inline_code_bg()),
            border: theme.inline_code_border().map(|color| CodeBorder {
                color,
                dashed: false,
            }),
            radius: 3.0,
            pad_x: PAD_X,
            pad_y: PAD_Y,
            bold: false,
            shadow: CodeShadow::None,
        },
        InlineCodeStyle::Preset(p) => resolve_preset(*p, dark, theme),
        InlineCodeStyle::Custom(c) => resolve_custom(theme, c),
    }
}

fn resolve_preset(p: InlineCodePreset, dark: bool, _theme: &Theme) -> CodeVisual {
    let base = CodeVisual {
        fg: Color32::WHITE,
        bg: CodeBg::Transparent,
        border: None,
        radius: 6.0,
        pad_x: 6.0,
        pad_y: 1.5,
        bold: false,
        shadow: CodeShadow::None,
    };
    match p {
        InlineCodePreset::Default => CodeVisual {
            fg: if dark { rgb("#f0abfc") } else { rgb("#db2777") },
            bg: CodeBg::Solid(if dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 15)
            } else {
                rgb("#f4f6fc")
            }),
            border: Some(CodeBorder {
                color: if dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 18)
                } else {
                    Color32::from_rgba_unmultiplied(20, 30, 60, 18)
                },
                dashed: false,
            }),
            ..base
        },
        InlineCodePreset::Soft => CodeVisual {
            fg: if dark { rgb("#c7d2fe") } else { rgb("#4f46e5") },
            bg: CodeBg::Solid(if dark {
                Color32::from_rgba_unmultiplied(139, 147, 255, 43)
            } else {
                Color32::from_rgba_unmultiplied(99, 102, 241, 26)
            }),
            radius: 7.0,
            ..base
        },
        InlineCodePreset::Pill => CodeVisual {
            fg: if dark { rgb("#d8dcff") } else { rgb("#4338ca") },
            bg: CodeBg::Solid(if dark {
                Color32::from_rgba_unmultiplied(139, 147, 255, 41)
            } else {
                // color-mix(in srgb, #6366f1 11%, #fff)
                rgb("#eeeefe")
            }),
            border: Some(CodeBorder {
                color: if dark {
                    Color32::from_rgba_unmultiplied(139, 147, 255, 61)
                } else {
                    Color32::from_rgba_unmultiplied(99, 102, 241, 43)
                },
                dashed: false,
            }),
            radius: 999.0,
            pad_x: 10.0,
            pad_y: 2.0,
            bold: false,
            ..base
        },
        InlineCodePreset::Outline => CodeVisual {
            fg: if dark { rgb("#e6ecfb") } else { rgb("#232b40") },
            bg: CodeBg::Transparent,
            border: Some(CodeBorder {
                color: if dark {
                    Color32::from_rgba_unmultiplied(168, 176, 255, 115)
                } else {
                    // color-mix(in srgb, #6366f1 38%, var(--line))
                    Color32::from_rgba_unmultiplied(91, 95, 223, 108)
                },
                dashed: false,
            }),
            ..base
        },
        InlineCodePreset::Accent => CodeVisual {
            fg: Color32::WHITE,
            bg: CodeBg::Gradient(rgb("#6366f1"), rgb("#8b5cf6")),
            radius: 7.0,
            pad_x: 7.0,
            pad_y: 2.0,
            bold: true,
            shadow: CodeShadow::Accent,
            ..base
        },
        InlineCodePreset::Terminal => CodeVisual {
            fg: if dark { rgb("#86efac") } else { rgb("#a7f3d0") },
            bg: CodeBg::Solid(if dark { rgb("#070d1c") } else { rgb("#0f172a") }),
            border: Some(CodeBorder {
                color: if dark {
                    Color32::from_rgba_unmultiplied(148, 163, 184, 64)
                } else {
                    rgb("#1e293b")
                },
                dashed: false,
            }),
            radius: 5.0,
            pad_x: 6.0,
            pad_y: 1.5,
            bold: true,
            shadow: CodeShadow::InsetTop,
            ..base
        },
    }
}

fn resolve_custom(_theme: &Theme, c: &InlineCodeCustom) -> CodeVisual {
    let c = c.clone().sanitized();
    let fg = rgb(&c.fg);
    let bg = if c.bg.eq_ignore_ascii_case("transparent") {
        CodeBg::Transparent
    } else {
        CodeBg::Solid(rgb(&c.bg))
    };
    let border = match c.border {
        InlineCodeBorder::None => None,
        InlineCodeBorder::Solid | InlineCodeBorder::Dashed => Some(CodeBorder {
            color: Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 92),
            dashed: c.border == InlineCodeBorder::Dashed,
        }),
    };
    let capsule = c.radius >= 999;
    CodeVisual {
        fg,
        bg,
        border,
        radius: if capsule { 999.0 } else { c.radius as f32 },
        pad_x: if capsule { 10.0 } else { 6.0 },
        pad_y: if capsule { 2.0 } else { 1.5 },
        bold: c.bold,
        shadow: CodeShadow::None,
    }
}

/// 行内代码的常规字族（`markd-core-font` 按「设置 → 高级 → 行内代码」注册）。
const INLINE_FAMILY: &str = "markd-code-inline";
/// 行内代码的粗体字族：字体库只下 Regular，egui 也不合成粗体，
/// 所以粗体统一回退到 JetBrains Mono Bold。
const INLINE_BOLD_FAMILY: &str = "markd-code-bold";

/// 判断一个 section 是不是行内代码片：等宽字族 + 垂直居中 + 透明背景。
///
/// 不能再靠文字色判断（芯片预设/自定义会换字色），也不能只认 `Monospace`——
/// 行内代码现在用 [`INLINE_FAMILY`] 具名字族。
pub fn is_inline_code_family(family: &FontFamily) -> bool {
    match family {
        FontFamily::Monospace => true,
        FontFamily::Name(n) => {
            let n = n.as_ref();
            n == INLINE_FAMILY || n == INLINE_BOLD_FAMILY
        }
        FontFamily::Proportional => false,
    }
}

fn is_inline_code_section(f: &TextFormat) -> bool {
    is_inline_code_family(&f.font_id.family)
        && f.valign == egui::Align::Center
        && f.background == Color32::TRANSPARENT
}

/// 给文本格式填上芯片样式对应的字色与字重。`px` 是最终像素字号
/// （行内 0.88em，弹窗预览直接给 11px）。
pub fn chip_text_format_px(theme: &Theme, px: f32, style: &InlineCodeStyle) -> TextFormat {
    let v = resolve_code_visual(theme, style);
    let family = if v.bold {
        FontFamily::Name(INLINE_BOLD_FAMILY.into())
    } else {
        FontFamily::Name(INLINE_FAMILY.into())
    };
    TextFormat {
        font_id: FontId::new(px, family),
        color: v.fg,
        // 背景由 inline_code_bg_shapes 画圆角 / 渐变，不使用 TextFormat 的直角底色。
        background: Color32::TRANSPARENT,
        // 透明背景时 epaint 不会读取 expand_bg；借它把内边距传给排版层
        // （reserve_inline_code_padding 用它在芯片前后各留出 pad_x）。
        // 普通反引号（Legacy）同样要预留，且除了芯片内边距还要留出与相邻
        // 正文之间的空隙，否则芯片两端的边框会直接贴住相邻正文。
        expand_bg: v.pad_x + GAP_X,
        valign: egui::Align::Center,
        ..Default::default()
    }
}

/// 行内正文口径：字号 0.88em。
pub fn chip_text_format(theme: &Theme, size: f32, style: &InlineCodeStyle) -> TextFormat {
    chip_text_format_px(theme, size * 0.88, style)
}

/// 排版后给芯片左右各让出 pad_x，避免圆角底色/边框压到相邻汉字。
pub fn reserve_inline_code_padding(job: &mut LayoutJob) {
    let n = job.sections.len();
    for i in 0..n {
        let f = &job.sections[i].format;
        if !is_inline_code_section(f) {
            continue;
        }
        let pad = f.expand_bg;
        if pad <= 0.0 || pad > 32.0 {
            continue;
        }
        job.sections[i].leading_space += pad;
        if i + 1 < n {
            job.sections[i + 1].leading_space += pad;
        }
    }
}

/// 圆角矩形的线性渐变网格（135°，左上 → 右下）。
pub fn gradient_round_rect_shapes(
    rect: Rect,
    radius: f32,
    c0: Color32,
    c1: Color32,
) -> Vec<egui::Shape> {
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let r = radius.clamp(0.0, w.min(h) * 0.5);
    let color_at = |p: Pos2| {
        let t = (((p.x - rect.left()) / w + (p.y - rect.top()) / h) * 0.5).clamp(0.0, 1.0);
        mix(c0, c1, t)
    };
    let mut pts: Vec<Pos2> = Vec::new();
    // 四个圆角各取 4 段，顺时针生成边界（矩形局部坐标系）。
    let corners = [
        (rect.right() - r, rect.bottom() - r, 0.0f32),
        (rect.left() + r, rect.bottom() - r, 90.0),
        (rect.left() + r, rect.top() + r, 180.0),
        (rect.right() - r, rect.top() + r, 270.0),
    ];
    for (cx, cy, start) in corners {
        for k in 0..=4 {
            let a = (start + 90.0 * k as f32 / 4.0).to_radians();
            pts.push(Pos2::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    let center = rect.center();
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: color_at(center),
    });
    for &p in &pts {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p,
            uv: egui::epaint::WHITE_UV,
            color: color_at(p),
        });
    }
    let m = pts.len() as u32;
    for i in 0..m {
        mesh.indices.push(0);
        mesh.indices.push(1 + i);
        mesh.indices.push(1 + (i + 1) % m);
    }
    vec![egui::Shape::mesh(mesh)]
}

/// 芯片底（阴影 / 背景 / 描边）的 Shape 列表，供渲染态纯 shapes 路径复用。
pub fn chip_surface_shapes(rect: Rect, visual: &CodeVisual, alpha: f32) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    let radius = visual
        .radius
        .min(rect.height() * 0.5)
        .min(rect.width() * 0.5)
        .max(0.0) as u8;
    match visual.shadow {
        CodeShadow::Accent => {
            // 0 6px 14px -8px rgba(99,102,241,.72)：向下偏移的柔和紫色阴影。
            let sh = rect
                .translate(Vec2::new(0.0, 3.0))
                .expand2(Vec2::new(1.0, 2.0));
            let mut rs = egui::epaint::RectShape::new(
                sh,
                egui::CornerRadius::same(radius),
                Color32::from_rgba_unmultiplied(99, 102, 241, (0.50 * alpha * 255.0) as u8),
                Stroke::NONE,
                egui::StrokeKind::Inside,
            );
            rs.blur_width = 7.0;
            shapes.push(egui::Shape::Rect(rs));
        }
        CodeShadow::InsetTop => {
            // inset 0 1px 0 rgba(255,255,255,.09)
            shapes.push(egui::Shape::line_segment(
                [
                    Pos2::new(rect.left() + radius as f32 * 0.5, rect.top() + 1.0),
                    Pos2::new(rect.right() - radius as f32 * 0.5, rect.top() + 1.0),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 23)),
            ));
        }
        CodeShadow::None => {}
    }
    match visual.bg {
        CodeBg::Transparent => {}
        CodeBg::Solid(color) => {
            shapes.push(egui::Shape::rect_filled(
                rect,
                egui::CornerRadius::same(radius),
                with_alpha(color, alpha),
            ));
        }
        CodeBg::Gradient(c0, c1) => {
            shapes.extend(gradient_round_rect_shapes(
                rect,
                radius as f32,
                with_alpha(c0, alpha),
                with_alpha(c1, alpha),
            ));
        }
    }
    if let Some(b) = visual.border {
        let color = with_alpha(b.color, alpha);
        let stroke = Stroke::new(1.0, color);
        if b.dashed {
            let pts = rounded_rect_path(rect, radius as f32);
            shapes.extend(egui::Shape::dashed_line(&pts, stroke, 4.0, 3.0));
        } else {
            shapes.push(egui::Shape::rect_stroke(
                rect,
                egui::CornerRadius::same(radius),
                stroke,
                egui::StrokeKind::Inside,
            ));
        }
    }
    shapes
}

/// 画一个芯片的底（阴影 / 渐变 / 圆角描边 / 内高光）。
pub fn paint_chip_surface(painter: &egui::Painter, rect: Rect, visual: &CodeVisual, alpha: f32) {
    for sh in chip_surface_shapes(rect, visual, alpha) {
        painter.add(sh);
    }
}

fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        (c.a() as f32 * alpha.clamp(0.0, 1.0)) as u8,
    )
}

fn rounded_rect_path(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    let mut pts = Vec::new();
    let corners = [
        (rect.right() - r, rect.bottom() - r, 0.0f32),
        (rect.left() + r, rect.bottom() - r, 90.0),
        (rect.left() + r, rect.top() + r, 180.0),
        (rect.right() - r, rect.top() + r, 270.0),
    ];
    for (cx, cy, start) in corners {
        for k in 0..=3 {
            let a = (start + 90.0 * k as f32 / 3.0).to_radians();
            pts.push(Pos2::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts.push(pts[0]);
    pts
}

/// 预览芯片的字形度量。绘制与尺寸计算共用，保证 `paint_preview_chip` 画出的
/// 芯片和 `preview_chip_size` 居中预留的空间一致。
struct PreviewChipLayout {
    galley: std::sync::Arc<egui::text::Galley>,
    width: f32,
    height: f32,
    /// 首个字形框左上角相对 `painter.galley(origin, …)` 原点的偏移。
    glyph_off: Vec2,
    pad_y: f32,
}

fn preview_chip_layout(
    ctx: &egui::Context,
    theme: &Theme,
    style: &InlineCodeStyle,
    text: &str,
    px: f32,
) -> PreviewChipLayout {
    let visual = resolve_code_visual(theme, style);
    let fmt = chip_text_format_px(theme, px, style);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.append(text, 0.0, fmt);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let size = galley.size();
    let (height, glyph_off) = if let Some(gl) = galley.rows.first().and_then(|r| r.glyphs.first()) {
        let asc = gl.font_ascent.max(0.0);
        let desc = (gl.font_height - gl.font_ascent).max(0.0);
        // 芯片高度只包住字身框（与正文 `inline_code_bg_shapes` 同口径）；
        // 字形基线在排版原点下方 `gl.pos.y`，子集框顶在 `gl.pos.y - asc`。
        (
            (asc + desc) + visual.pad_y * 2.0,
            Vec2::new(gl.pos.x, gl.pos.y - asc),
        )
    } else {
        (size.y + visual.pad_y * 2.0, Vec2::ZERO)
    };
    PreviewChipLayout {
        galley,
        width: size.x + visual.pad_x * 2.0,
        height,
        glyph_off,
        pad_y: visual.pad_y,
    }
}

/// 弹窗预览 / 卡片样例：按网页 `.icp-sample` 的像素字号排一个芯片并画出来。
/// 返回占用的矩形（含上下阴影余量）。
pub fn paint_preview_chip(
    painter: &egui::Painter,
    top_left: Pos2,
    ctx: &egui::Context,
    theme: &Theme,
    style: &InlineCodeStyle,
    text: &str,
    px: f32,
    alpha: f32,
) -> Rect {
    let layout = preview_chip_layout(ctx, theme, style, text, px);
    let visual = resolve_code_visual(theme, style);
    let chip = Rect::from_min_size(top_left, Vec2::new(layout.width, layout.height));
    paint_chip_surface(painter, chip, &visual, alpha);
    // 字形框左上角正好落在芯片内边距处。此前把基线上移量又加了一次，
    // 预览条和卡片样例里的文字会掉到芯片下沿之外。
    let origin = Pos2::new(
        top_left.x + visual.pad_x - layout.glyph_off.x,
        top_left.y + layout.pad_y - layout.glyph_off.y,
    );
    painter.galley(origin, layout.galley, with_alpha(visual.fg, alpha));
    Rect::from_min_size(
        Pos2::new(chip.left() - 2.0, chip.top() - 2.0),
        Vec2::new(chip.width() + 4.0, chip.height() + 6.0),
    )
}

/// 弹窗预览 / 卡片样例尺寸（不真正绘制，用于居中排版）。
pub fn preview_chip_size(
    ctx: &egui::Context,
    theme: &Theme,
    style: &InlineCodeStyle,
    text: &str,
    px: f32,
) -> Vec2 {
    let layout = preview_chip_layout(ctx, theme, style, text, px);
    Vec2::new(layout.width, layout.height)
}

/// 把 HTML 实体粗解码（复制自网页的 `&lt;` 等，仅用于预览/展示文本）。
pub fn decode_preview_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

// ---------------------------------------------------------------------------
// 行内代码 chips 的 LayoutJob 格式与底形绘制
// ---------------------------------------------------------------------------

/// 行内代码的排版格式：字号 0.88、品红/天蓝文字、垂直居中对齐。
/// 背景不在这里画——TextFormat 的背景只能是直角矩形，圆角代码片
/// 由 [`inline_code_bg_shapes`] 在文字下层单独绘制。
pub fn inline_code_format(theme: &Theme, size: f32) -> TextFormat {
    TextFormat {
        font_id: FontId::new(size * 0.88, FontFamily::Name(INLINE_FAMILY.into())),
        color: theme.inline_code_fg(),
        background: Color32::TRANSPARENT,
        // 透明背景不会真的绘制底色，只借 expand_bg 把「芯片内边距 + 与相邻
        // 正文的空隙」传给排版层，由 reserve_inline_code_padding 在前后预留。
        expand_bg: resolve_code_visual(theme, &InlineCodeStyle::Legacy).pad_x + GAP_X,
        valign: egui::Align::Center,
        ..Default::default()
    }
}

/// 行内代码的字符区间（基于 galley 文本的字符下标）：
/// 等宽字族（含 `markd-code-bold`）+ 垂直居中 + 透明背景的 section 就是代码片
/// （不能再靠文字色判断——芯片预设/自定义会换字色）。
pub fn inline_code_ranges(galley: &egui::Galley) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    // 大部分段落没有行内代码：先按 section 格式快速判空，避免每帧对超长
    // 纯文本做一次全文 `chars().count()`。
    if !galley
        .job
        .sections
        .iter()
        .any(|sec| is_inline_code_section(&sec.format))
    {
        return out;
    }
    let mut pos = 0usize;
    for sec in &galley.job.sections {
        let bytes = sec.byte_range.start.0..sec.byte_range.end.0;
        let n = galley.job.text[bytes].chars().count();
        let f = &sec.format;
        if is_inline_code_section(f) {
            out.push((pos, pos + n));
        }
        pos += n;
    }
    out
}

/// 行内代码片：按字符区间映射到每行的矩形，画圆角底色。
///
/// 内边距按实测定：16px 正文里源文的空格推进 4.1px，等宽字符单元 8.5px 而字母
/// 实际墨迹只有约 3–7px（左右各有 ~2.7px 字距）。之前横向各放 3.0px，芯片边框
/// 距相邻汉字只剩 0.3px，等于把空格吞掉、方框直接贴上正文，而代码自己的字离
/// 边框还有 5.7px 空底——看着就是「空盒子挨着正文，字飘在中间」。收到 1.5px 后
/// 两侧各自留出 2.6px 可见空白，芯片也不再吞掉源文空格。
/// 竖向贴着等宽字形自己的字身框再放 2px：撑满整行会让标题里的代码片变成大方框。

/// 行内代码片：按字符区间映射到每行的矩形，画圆角底色。
/// 普通反引号沿用旧紧凑样式；`<code class="ic-chip">` 按预设/自定义样式绘制。
pub fn inline_code_bg_shapes(
    galley: &egui::Galley,
    origin: egui::Pos2,
    theme: &Theme,
) -> Vec<egui::Shape> {
    inline_code_bg_shapes_styled(galley, origin, theme, &[])
}

/// 与 [`inline_code_bg_shapes`] 相同，但每段代码按 `styles` 里的样式绘制
/// （顺序与 [`inline_code_ranges`] 一致；缺省回退旧反引号紧凑样式）。
pub fn inline_code_bg_shapes_styled(
    galley: &egui::Galley,
    origin: egui::Pos2,
    theme: &Theme,
    styles: &[InlineCodeStyle],
) -> Vec<egui::Shape> {
    let ranges = inline_code_ranges(galley);
    if ranges.is_empty() {
        return Vec::new();
    }
    let bg = theme.inline_code_bg();
    let border = theme.inline_code_border();
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        for (ri, &(cs, ce)) in ranges.iter().enumerate() {
            let lo = cs.max(rs);
            let hi = ce.min(re);
            if lo >= hi {
                continue;
            }
            let style = effective_inline_code_style(
                &styles.get(ri).cloned().unwrap_or(InlineCodeStyle::Legacy),
            );
            let visual = resolve_code_visual(theme, &style);
            let legacy = matches!(style, InlineCodeStyle::Legacy);
            // 芯片左右边界必须取代码自身字形的推进边界：`pos_from_cursor(hi)`
            // 在下一段带 leading_space（预留的芯片空隙）时会直接跳到下一个字形，
            // 导致右边界把预留空隙吞掉、边框又贴回正文。
            let rs_char = rs;
            let glo = lo.saturating_sub(rs_char).min(row.glyphs.len());
            let ghi = hi.saturating_sub(rs_char).min(row.glyphs.len());
            // 字形坐标相对所在行，必须补上 `row.pos.x`：列表编辑态的整体平移、
            // 居中/右对齐段落的行偏移都在 `row.pos.x` 上，漏加会让芯片底框
            // 整体偏到文字左边。
            let row_x = row.pos.x;
            let (x0, x1) = if glo < ghi {
                let first = &row.glyphs[glo];
                let last = &row.glyphs[ghi - 1];
                (row_x + first.pos.x, row_x + last.pos.x + last.advance_width)
            } else {
                (
                    galley.pos_from_cursor(egui::text::CCursor::new(lo)).left(),
                    galley.pos_from_cursor(egui::text::CCursor::new(hi)).left(),
                )
            };
            // 相邻字形边界：先找左右最近的非空白字形（空白字符是代码片之间
            // 的正常间隔，不能当成邻居）。
            let prev_idx = row.glyphs[..lo.saturating_sub(rs).min(row.glyphs.len())]
                .iter()
                .enumerate()
                .rev()
                .find(|(_, g)| !g.chr.is_whitespace())
                .map(|(i, _)| i);
            let next_idx = row.glyphs[hi.saturating_sub(rs).min(row.glyphs.len())..]
                .iter()
                .enumerate()
                .find(|(_, g)| !g.chr.is_whitespace())
                .map(|(i, _)| i + hi.saturating_sub(rs).min(row.glyphs.len()));
            let prev_edge =
                prev_idx.map(|i| row_x + row.glyphs[i].pos.x + row.glyphs[i].advance_width);
            let next_edge = next_idx.map(|i| row_x + row.glyphs[i].pos.x);
            // 判断左右邻居是否也是代码片：两个芯片共享同一段间隙时，各自最多
            // 只能占「间隙减最小留白」的一半，否则排版没让足（列表重建 section、
            // 表格/对齐重排等）时两个圆角框会互相压住。普通正文邻居只要求
            // 不越过字形边界，不抢它的空间。
            let in_chip = |gi: usize| -> bool {
                let k = rs + gi;
                ranges.iter().any(|&(a, b)| k >= a && k < b)
            };
            let prev_is_chip = prev_idx.is_some_and(in_chip);
            let next_is_chip = next_idx.is_some_and(in_chip);
            let desired_l = if legacy { PAD_X } else { visual.pad_x };
            let desired_r = if legacy { PAD_X } else { visual.pad_x };
            let gap_l = prev_edge.map(|e| (x0 - e).max(0.0));
            let gap_r = next_edge.map(|e| (e - x1).max(0.0));
            const CHIP_MIN_GAP: f32 = 2.0;
            let cap_for = |gap: Option<f32>, neighbor_is_chip: bool, desired: f32| -> f32 {
                match gap {
                    Some(g) if neighbor_is_chip => desired.min(((g - CHIP_MIN_GAP).max(0.0)) * 0.5),
                    Some(g) => desired.min(g),
                    None => desired,
                }
            };
            let pad_l = cap_for(gap_l, prev_is_chip, desired_l);
            let pad_r = cap_for(gap_r, next_is_chip, desired_r);
            // 竖向贴着等宽字形自己的字身框（基线 ± 该字号的上伸/下延），不再撑满整行。
            let mut top = f32::INFINITY;
            let mut bottom = f32::NEG_INFINITY;
            for (gi, gl) in row.glyphs.iter().enumerate() {
                let k = rs + gi;
                if k < lo || k >= hi {
                    continue;
                }
                let desc = (gl.font_height - gl.font_ascent).max(0.0);
                top = top.min(gl.pos.y - gl.font_ascent);
                bottom = bottom.max(gl.pos.y + desc);
            }
            let pad_y = visual.pad_y;
            let (ty, by) = if bottom > top {
                (top - pad_y, bottom + pad_y)
            } else {
                // 区间里一个字形都没有（被折断到别的行等极端情况）：退回行框。
                (1.0, row.row.size.y - 1.0)
            };
            let rect = Rect::from_min_max(
                Pos2::new(x0 - pad_l, row.pos.y + ty),
                Pos2::new(x1.max(x0) + pad_r, row.pos.y + by),
            )
            .translate(origin.to_vec2());
            if legacy {
                shapes.push(egui::Shape::rect_filled(rect, 3.0, bg));
                if let Some(c) = border {
                    shapes.push(egui::Shape::rect_stroke(
                        rect,
                        3.0,
                        Stroke::new(1.0, c),
                        egui::StrokeKind::Inside,
                    ));
                }
            } else {
                shapes.extend(chip_surface_shapes(rect, &visual, 1.0));
            }
        }
    }
    shapes
}
