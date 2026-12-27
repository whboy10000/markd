//! 矢量文本：把节点文字按字形轮廓描边成空心线框。
//!
//! 与普通实心文字的区别只在绘制：字体、字号、加粗、斜体、上下标、下划线、
//! 删除线、水平对齐、竖排等排版参数都沿用 `NodeStyleOverride`。字形轮廓来自
//! 当前 egui 已注册的同一套字体（`FontDefinitions`），所以选什么字体就描什么
//! 字体的轮廓，缺字时沿家族的兜底链逐个查找。

use super::*;
use ab_glyph::{Font, FontRef, OutlineCurve, Point as GlyphPoint};
use egui::epaint::text::FontDefinitions;
use egui::epaint::{Mesh, Vertex};
use egui::text::FontFamily;
use lyon::geom::point;
use lyon::lyon_tessellation::{
    BuffersBuilder, LineCap, LineJoin, StrokeOptions, StrokeTessellator, StrokeVertex,
    VertexBuffers,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// 单个字形在字体单位下的轮廓与前进宽度。
#[derive(Clone, Debug)]
struct GlyphOutline {
    curves: Vec<OutlineCurve>,
    advance: f32,
    units_per_em: f32,
}

type GlyphCacheKey = (String, u32, char);

fn glyph_cache() -> &'static Mutex<HashMap<GlyphCacheKey, Option<Arc<GlyphOutline>>>> {
    static CACHE: OnceLock<Mutex<HashMap<GlyphCacheKey, Option<Arc<GlyphOutline>>>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 取某字体族在 egui 里的兜底链（找不到具名族时退回正文族）。
fn family_font_keys(defs: &FontDefinitions, family: &FontFamily) -> Vec<String> {
    let mut keys = defs.families.get(family).cloned().unwrap_or_default();
    if keys.is_empty() && *family != FontFamily::Proportional {
        keys = defs
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
    }
    keys
}

/// 按兜底链查一个字符的字形轮廓；空白字符返回空轮廓但保留前进宽度。
fn lookup_glyph(defs: &FontDefinitions, keys: &[String], ch: char) -> Option<Arc<GlyphOutline>> {
    if ch == '\n' || ch == '\r' {
        return None;
    }
    let mut cache = glyph_cache().lock().ok()?;
    for key in keys {
        let Some(data) = defs.font_data.get(key) else {
            continue;
        };
        let ck: GlyphCacheKey = (key.clone(), data.index, ch);
        if let Some(hit) = cache.get(&ck) {
            if let Some(outline) = hit {
                return Some(outline.clone());
            }
            continue;
        }
        let parsed = match FontRef::try_from_slice_and_index(data.bytes(), data.index) {
            Ok(font) => font,
            Err(_) => {
                cache.insert(ck, None);
                continue;
            }
        };
        let gid = parsed.glyph_id(ch);
        let advance = parsed.h_advance_unscaled(gid);
        let units_per_em = parsed.units_per_em().unwrap_or(1000.0);
        let curves = parsed.outline(gid).map(|o| o.curves).unwrap_or_default();
        let entry = if ch.is_whitespace() || !curves.is_empty() {
            Some(Arc::new(GlyphOutline {
                curves,
                advance: if advance > 0.0 {
                    advance
                } else {
                    units_per_em * 0.5
                },
                units_per_em,
            }))
        } else {
            None
        };
        let hit = entry.clone();
        cache.insert(ck, entry);
        if let Some(outline) = hit {
            return Some(outline);
        }
    }
    None
}

fn curve_end(curve: &OutlineCurve) -> GlyphPoint {
    match curve {
        OutlineCurve::Line(_, p1) => *p1,
        OutlineCurve::Quad(_, _, p2) => *p2,
        OutlineCurve::Cubic(_, _, _, p3) => *p3,
    }
}

fn curve_start(curve: &OutlineCurve) -> GlyphPoint {
    match curve {
        OutlineCurve::Line(p0, _)
        | OutlineCurve::Quad(p0, _, _)
        | OutlineCurve::Cubic(p0, _, _, _) => *p0,
    }
}

/// 把矢量文本节点画成空心轮廓：只描字形边界，不填充内部。
pub(crate) fn draw_vector_text(
    painter: &egui::Painter,
    rect: Rect,
    node: &crate::ArchNode,
    style: &crate::ArchitectureStyle,
    zoom: f32,
) {
    use crate::{TextAlignH, TextAlignV, TextDirection};

    let base_fs = node
        .style
        .font_size
        .unwrap_or(style.font_size)
        .clamp(8.0, 220.0)
        * zoom.clamp(0.4, 2.4);
    let color = node.style.text_color.unwrap_or(style.text);
    let bold = node.style.bold.unwrap_or(false);
    let italic = node.style.italic.unwrap_or(false);
    let underline = node.style.underline.unwrap_or(false);
    let strikethrough = node.style.strikethrough.unwrap_or(false);
    let superscript = node.style.superscript.unwrap_or(false);
    let subscript = node.style.subscript.unwrap_or(false);
    let letter_spacing = node.style.letter_spacing.unwrap_or(0.0) * zoom;
    let line_height = node.style.line_height.unwrap_or(1.25).clamp(0.8, 3.0);
    let h_align = node.style.h_align.unwrap_or(TextAlignH::Center);
    let v_align = node.style.v_align.unwrap_or(TextAlignV::Center);
    let direction = node
        .style
        .text_direction
        .unwrap_or(TextDirection::Horizontal);
    let script_scale = if superscript || subscript { 0.72 } else { 1.0 };
    let glyph_fs = base_fs * script_scale;
    let shear = if italic { 0.2126 } else { 0.0 };
    let stroke_w = (if bold { 2.1 } else { 1.15 }) * zoom.clamp(0.6, 1.8);

    let mut defs = painter.ctx().fonts(|f| f.definitions().clone());
    if defs.font_data.is_empty() {
        // 未显式安装字体的 Context 走 egui 内置默认字体。
        defs = FontDefinitions::default();
    }
    let family = arch_font_family(node.style.font_family.as_deref());
    let keys = family_font_keys(&defs, &family);

    let text = decorated_text(node);
    let raw_lines: Vec<String> = match direction {
        TextDirection::Horizontal => text.lines().map(str::to_string).collect(),
        TextDirection::VerticalLtr => text.chars().map(|c| c.to_string()).collect(),
        TextDirection::VerticalRtl => text.chars().rev().map(|c| c.to_string()).collect(),
    };
    if raw_lines.is_empty() {
        return;
    }

    // 逐行取字形并计算行宽。
    let mut lines: Vec<(Vec<(Option<Arc<GlyphOutline>>, f32)>, f32)> = Vec::new();
    for line in &raw_lines {
        let mut glyphs = Vec::new();
        let mut width = 0.0;
        let mut count = 0usize;
        for ch in line.chars() {
            let outline = lookup_glyph(&defs, &keys, ch);
            let advance = outline
                .as_ref()
                .map(|g| g.advance / g.units_per_em * glyph_fs)
                .unwrap_or(glyph_fs * 0.5);
            width += advance;
            if count > 0 {
                width += letter_spacing;
            }
            count += 1;
            glyphs.push((outline, advance));
        }
        lines.push((glyphs, width));
    }

    let line_box_h = base_fs * line_height;
    let total_h = line_box_h * lines.len() as f32;
    let pad = style.node_padding * zoom;
    let top_y = match v_align {
        TextAlignV::Top => rect.top() + pad,
        TextAlignV::Center => rect.center().y - total_h * 0.5,
        TextAlignV::Bottom => rect.bottom() - pad - total_h,
    };

    let mut builder = lyon::path::Path::builder();
    let mut has_curves = false;
    let mut last_end: Option<(f32, f32)> = None;
    let mut underline_ranges: Vec<(f32, f32, f32)> = Vec::new();
    let mut strike_ranges: Vec<(f32, f32, f32)> = Vec::new();

    for (row, (glyphs, width)) in lines.iter().enumerate() {
        let row_top = top_y + row as f32 * line_box_h;
        // 以 em 框中心对齐行盒中心（字体坐标系 y 向上：上伸 0.88em、下伸 0.12em）。
        let baseline = row_top
            + line_box_h * 0.5
            + (0.88 - 0.12) * 0.5 * glyph_fs
            + if superscript {
                -base_fs * 0.28
            } else if subscript {
                base_fs * 0.20
            } else {
                0.0
            };
        let start_x = match h_align {
            TextAlignH::Left => rect.left() + pad,
            TextAlignH::Center => rect.center().x - width * 0.5,
            TextAlignH::Right => rect.right() - pad - width,
        };
        if underline {
            underline_ranges.push((start_x, start_x + *width, baseline + base_fs * 0.12));
        }
        if strikethrough {
            strike_ranges.push((start_x, start_x + *width, baseline - base_fs * 0.28));
        }
        let mut pen_x = start_x;
        for (outline, advance) in glyphs {
            if let Some(glyph) = outline {
                if !glyph.curves.is_empty() {
                    let scale = glyph_fs / glyph.units_per_em;
                    let map = |p: GlyphPoint| -> lyon::math::Point {
                        let x = pen_x + p.x * scale + p.y * scale * shear;
                        let y = baseline - p.y * scale;
                        point(x, y)
                    };
                    for curve in &glyph.curves {
                        let start = curve_start(curve);
                        let end = curve_end(curve);
                        let (sx, sy) = (start.x, start.y);
                        let need_move = match last_end {
                            None => true,
                            Some((lx, ly)) => (lx - sx).abs() > 0.5 || (ly - sy).abs() > 0.5,
                        };
                        if need_move {
                            if last_end.is_some() {
                                builder.close();
                            }
                            builder.begin(map(start));
                            has_curves = true;
                        }
                        match curve {
                            OutlineCurve::Line(_, p1) => {
                                builder.line_to(map(*p1));
                            }
                            OutlineCurve::Quad(_, p1, p2) => {
                                builder.quadratic_bezier_to(map(*p1), map(*p2));
                            }
                            OutlineCurve::Cubic(_, p1, p2, p3) => {
                                builder.cubic_bezier_to(map(*p1), map(*p2), map(*p3));
                            }
                        }
                        last_end = Some((end.x, end.y));
                    }
                }
            }
            pen_x += advance + letter_spacing;
        }
    }
    if has_curves {
        builder.close();
        let path = builder.build();
        let mut geometry: VertexBuffers<egui::epaint::Vertex, u32> = VertexBuffers::new();
        let mut tessellator = StrokeTessellator::new();
        let options = StrokeOptions::tolerance(0.08)
            .with_line_width(stroke_w)
            .with_line_join(LineJoin::Round)
            .with_line_cap(LineCap::Round);
        let _ = tessellator.tessellate_path(
            &path,
            &options,
            &mut BuffersBuilder::new(&mut geometry, |v: StrokeVertex| Vertex {
                pos: pos2(v.position().x, v.position().y),
                uv: pos2(0.0, 0.0),
                color,
            }),
        );
        if !geometry.indices.is_empty() && !geometry.vertices.is_empty() {
            let mut mesh = Mesh::default();
            mesh.vertices = geometry.vertices;
            mesh.indices = geometry.indices;
            painter.add(Shape::mesh(mesh));
        }
    }
    let decor = Stroke::new(stroke_w.max(1.0), color);
    for (x0, x1, y) in underline_ranges
        .into_iter()
        .chain(strike_ranges.into_iter())
    {
        if x1 > x0 {
            painter.line_segment([pos2(x0, y), pos2(x1, y)], decor);
        }
    }
}

#[cfg(test)]
pub(crate) fn test_font_defs() -> FontDefinitions {
    use egui::FontData;
    // 优先用本地缓存里的 JetBrains Mono；没下载就退回 markd 的完整字体定义
    // （含系统字体），保证字体族链非空、字形轮廓查得到。
    let Some(regular) = markd_core_font::fonts::code_font_bytes().into_iter().next() else {
        return markd_core_font::fonts::definitions();
    };
    let mut defs = FontDefinitions::default();
    defs.font_data.insert(
        "markd-test-mono".to_owned(),
        std::sync::Arc::new(FontData::from_owned(regular)),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        defs.families
            .entry(family)
            .or_default()
            .insert(0, "markd-test-mono".to_owned());
    }
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_glyph_finds_outline_in_configured_fonts() {
        let ctx = egui::Context::default();
        ctx.set_fonts(test_font_defs());
        let mut first = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                ..Default::default()
            },
            |_ui| {},
        );
        first.textures_delta.clear();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                ..Default::default()
            },
            |ui| {
                let defs = ui.ctx().fonts(|f| f.definitions().clone());
                let keys = family_font_keys(&defs, &FontFamily::Proportional);
                assert!(!keys.is_empty(), "字体族应有字体链");
                let glyph = lookup_glyph(&defs, &keys, 'A').expect("应有 A 的字形轮廓");
                assert!(!glyph.curves.is_empty());
            },
        );
        output.textures_delta.clear();
    }
}
