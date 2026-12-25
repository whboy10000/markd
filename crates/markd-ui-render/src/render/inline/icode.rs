//! 行内代码芯片样式解析与绘制：1:1 对齐参考网页 `markdown-toolbar.html`
//! 的 `IC_PRESETS` / `icCustomVars`（浅色与深色两套配色）。

use super::*;
use crate::inline_code::{
    InlineCodeBorder, InlineCodeCustom, InlineCodePreset, InlineCodeStyle,
};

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
    let [r, g, b] = crate::ast::parse_hex_rgb(hex).unwrap_or([0, 0, 0]);
    Color32::from_rgb(r, g, b)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// 解析一条样式到具体颜色与度量。
pub fn resolve_code_visual(theme: &Theme, style: &InlineCodeStyle) -> CodeVisual {
    let dark = theme.kind.is_dark();
    match style {
        InlineCodeStyle::Legacy => CodeVisual {
            fg: theme.inline_code_fg(),
            bg: CodeBg::Solid(theme.inline_code_bg()),
            border: theme.inline_code_border().map(|color| CodeBorder {
                color,
                dashed: false,
            }),
            radius: 3.0,
            pad_x: super::widget::PAD_X,
            pad_y: super::widget::PAD_Y,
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

/// 给文本格式填上芯片样式对应的字色与字重。`px` 是最终像素字号
/// （行内 0.88em，弹窗预览直接给 11px）。
pub fn chip_text_format_px(theme: &Theme, px: f32, style: &InlineCodeStyle) -> TextFormat {
    let v = resolve_code_visual(theme, style);
    let family = if v.bold {
        FontFamily::Name("markd-code-bold".into())
    } else {
        FontFamily::Monospace
    };
    TextFormat {
        font_id: FontId::new(px, family),
        color: v.fg,
        // 背景由 inline_code_bg_shapes 画圆角 / 渐变，不使用 TextFormat 的直角底色。
        background: Color32::TRANSPARENT,
        // 透明背景时 epaint 不会读取 expand_bg；借它把内边距传给排版层
        // （reserve_inline_code_padding 用它在芯片前后各留出 pad_x）。
        expand_bg: if matches!(style, InlineCodeStyle::Legacy) {
            0.0
        } else {
            v.pad_x
        },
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
        let is_code = f.valign == egui::Align::Center
            && (f.font_id.family == FontFamily::Monospace
                || matches!(&f.font_id.family, FontFamily::Name(n) if n.as_ref() == "markd-code-bold"))
            && f.background == Color32::TRANSPARENT;
        if !is_code {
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
            let sh = rect.translate(Vec2::new(0.0, 3.0)).expand2(Vec2::new(1.0, 2.0));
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
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * alpha.clamp(0.0, 1.0)) as u8)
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
    let (height, glyph_off) = if let Some(gl) = galley
        .rows
        .first()
        .and_then(|r| r.glyphs.first())
    {
        let asc = gl.font_ascent.max(0.0);
        let desc = (gl.font_height - gl.font_ascent).max(0.0);
        // 芯片高度只包住字身框（与正文 `inline_code_bg_shapes` 同口径）；
        // 字形基线在排版原点下方 `gl.pos.y`，子集框顶在 `gl.pos.y - asc`。
        (
            (asc + desc) + visual.pad_y * 2.0,
            Vec2::new(gl.pos.x, gl.pos.y - asc),
        )
    } else {
        (
            size.y + visual.pad_y * 2.0,
            Vec2::ZERO,
        )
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
