use crate::prelude::*;
use super::*;


/// 被收起节点及其全部后代在画布上隐藏。
pub fn hidden_nodes(style: &MindStyle, metas: &[NodeMeta]) -> Vec<bool> {
    let mut hidden = vec![false; metas.len()];
    for (i, meta) in metas.iter().enumerate() {
        if let Some(parent) = meta.parent {
            hidden[i] = hidden[parent] || style.collapsed.contains(&metas[parent].line);
        }
    }
    hidden
}

/// 以「覆盖」方式把图片铺满 rect，保持宽高比并居中裁切。
pub fn paint_cover_image(p: &egui::Painter, rect: Rect, tex: &egui::TextureHandle) {
    let size = tex.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let shown = size * scale;
    let du = (1.0 - rect.width() / shown.x).max(0.0) * 0.5;
    let dv = (1.0 - rect.height() / shown.y).max(0.0) * 0.5;
    let uv = Rect::from_min_max(
        egui::pos2(du, dv),
        egui::pos2(1.0 - du, 1.0 - dv),
    );
    p.image(tex.id(), rect, uv, Color32::WHITE);
}

pub fn luminance(c: Color32) -> f32 {
    (c.r() as f32 * 0.299 + c.g() as f32 * 0.587 + c.b() as f32 * 0.114) / 255.0
}

/// 深背景下把节点文字翻白，避免换了背景色后字和底糊在一起。
pub fn mind_text_color(bg: Option<Color32>, base: Color32) -> Color32 {
    match bg {
        Some(c) if luminance(c) < 0.45 => Color32::WHITE,
        _ => base,
    }
}

/// 节点字号随层级略微收缩：中心主题最大，一级分支次之。
pub fn node_font_scale(depth: usize) -> f32 {
    match depth {
        0 => 1.18,
        1 => 1.02,
        _ => 1.0,
    }
}

/// 只有中心主题默认加粗；分支保持常规字重，避免整张图字太重。
pub fn node_font_family(style: &MindStyle, depth: usize) -> FontFamily {
    let bold = style.bold || style.font_weight.is_bold() || depth == 0;
    font_family_for_bold(style, bold)
}

/// 单个节点用的字族：优先看该节点的加粗覆盖，其余回落到全局。
pub fn node_font_family_at(style: &MindStyle, idx: usize, depth: usize) -> FontFamily {
    font_family_for_bold(style, style.node_is_bold(idx, depth))
}

pub fn font_family_for_bold(style: &MindStyle, bold: bool) -> FontFamily {
    if style.mono {
        return if bold {
            FontFamily::Name("markd-code-bold".into())
        } else {
            FontFamily::Monospace
        };
    }
    if style.font_family == MindFont::System {
        if bold {
            FontFamily::Name("markd-bold".into())
        } else {
            FontFamily::Proportional
        }
    } else if style.font_family == MindFont::PuhuiTi && bold {
        // 普惠体单独加载了 Bold 文件，粗体直接走粗体字族。
        FontFamily::Name("markd-bold".into())
    } else {
        // 自定义字体没有单独的粗体文件时，直接用该字族，避免回退到默认字体。
        style.font_family.family()
    }
}

/// 节点内边距：中心主题最舒展，深层节点更紧凑。
pub fn node_padding(depth: usize, zoom: f32) -> (f32, f32) {
    // XMind 惯例：节点贴着文字收边，靠圆角和留白而不是厚 padding 撑开。
    let (x, y) = match depth {
        0 => (28.0, 14.0),
        1 => (20.0, 10.0),
        _ => (16.0, 8.0),
    };
    (x * zoom, y * zoom)
}

/// 排版时文字用 Placeholder，真正颜色在绘制阶段按节点底色决定。
pub fn text_color_for_placeholder(style: &MindStyle, theme: &Theme) -> Color32 {
    style.text_color.unwrap_or(theme.text)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn darken(c: Color32, t: f32) -> Color32 {
    mix(c, Color32::BLACK, t)
}

/// 按底色亮度选黑字或白字，保证任何主题下都有足够对比度。
pub fn contrast_text(fill: Color32) -> Color32 {
    if luminance(fill) < 0.6 {
        Color32::WHITE
    } else {
        Color32::from_rgb(47, 54, 66)
    }
}

/// 一个节点最终要画成什么样：填充、描边、文字与水印都由它统一决定。
pub struct NodePaint {
    pub fill: Color32,
    pub border: Color32,
    pub border_width: f32,
    pub text: Color32,
    pub shadow: Color32,
    pub border_style: MindBorderStyle,
}

pub fn node_paint(style: &MindStyle, theme: &Theme, meta: &NodeMeta, idx: usize) -> NodePaint {
    // 单节点样式优先：节点样式里点选的预设只覆盖当前节点。
    if let Some(node) = style.node_style_of(idx) {
        return NodePaint {
            fill: node.fill,
            border: node.border.unwrap_or_else(|| darken(node.fill, 0.22)),
            border_width: node.border_width,
            text: node.text_color.unwrap_or_else(|| contrast_text(node.fill)),
            shadow: Color32::from_black_alpha(if meta.depth == 0 { 44 } else { 22 }),
            border_style: if node.dashed {
                MindBorderStyle::Dashed
            } else {
                MindBorderStyle::Solid
            },
        };
    }
    let branch = style
        .theme
        .color(meta.branch, mind_palette_color(theme, meta.branch));
    let canvas = style.bg.unwrap_or(Color32::WHITE);
    // 参考 MindMaster：只有中心主题用实色，其余分支是白卡片 + 浅灰描边，
    // 层次靠留白和连线表达，不靠大块颜色堆叠。
    let card = if luminance(canvas) < 0.5 {
        mix(canvas, Color32::WHITE, 0.08)
    } else {
        Color32::WHITE
    };
    let card_border = mix(card, theme.text, 0.16);
    let (fill, border, text) = if let Some(fill) = style.fill {
        (
            fill,
            style.border.unwrap_or_else(|| darken(fill, 0.22)),
            style.text_color.unwrap_or_else(|| contrast_text(fill)),
        )
    } else if meta.depth == 0 {
        (
            branch,
            style.border.unwrap_or_else(|| {
                if luminance(branch) > 0.85 {
                    mix(branch, theme.text, 0.45)
                } else {
                    darken(branch, 0.12)
                }
            }),
            style.text_color.unwrap_or_else(|| contrast_text(branch)),
        )
    } else if meta.depth == 1 {
        // 一级分支直接使用配色方案里的颜色，和风格预览卡片一一对应。
        (
            branch,
            style.border.unwrap_or_else(|| darken(branch, 0.12)),
            style.text_color.unwrap_or_else(|| contrast_text(branch)),
        )
    } else {
        (
            card,
            style.border.unwrap_or(card_border),
            style.text_color.unwrap_or_else(|| contrast_text(card)),
        )
    };
    let root_light = meta.depth == 0 && luminance(branch) > 0.85;
    NodePaint {
        fill,
        border,
        border_width: if meta.depth == 0 {
            if root_light {
                style.border_width.max(1.0)
            } else {
                0.0
            }
        } else {
            style.border_width
        },
        text,
        shadow: Color32::from_black_alpha(if meta.depth == 0 { 44 } else { 22 }),
        border_style: style.border_style,
    }
}

/// 选中节点的显著提示色：统一用蓝色描边，和主题强调色区分开。
pub const SELECTION_BLUE: Color32 = Color32::from_rgb(0x00, 0x6A, 0xB1);

/// 选中蓝框的线宽，随缩放变化但始终可见。
pub fn selection_stroke(zoom: f32) -> Stroke {
    Stroke::new((2.5 * zoom).max(2.0), SELECTION_BLUE)
}

/// 选中蓝框外侧的淡蓝光晕，进一步强化提示。
pub fn selection_halo() -> Color32 {
    Color32::from_rgba_unmultiplied(0x00, 0x6A, 0xB1, 34)
}
