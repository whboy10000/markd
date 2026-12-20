//! 架构图节点里的 LaTeX 公式：RaTeX 原生排版 + epaint 图元绘制（与正文公式共用
//! `markd_ui_shared::math`），画布按主题文字色实时渲染，SVG 导出把三角网格转成矢量路径。

use crate::ArchitectureStyle;
use egui::{Color32, Rect, Shape};
use markd_ui_shared::math::{MathDisplay, RenderedMath, render_formula, transform_shapes};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// 公式节点默认字号（世界坐标像素）。
pub const FORMULA_FONT_SIZE: f32 = 24.0;

/// 去掉用户可能带上的 `$...$` / `$$...$$` 包裹，只保留纯 LaTeX 源码。
pub fn clean_latex_source(source: &str) -> String {
    let mut t = source.trim();
    loop {
        if t.len() >= 4 && t.starts_with("$$") && t.ends_with("$$") {
            t = t[2..t.len() - 2].trim();
        } else if t.len() >= 2 && t.starts_with('$') && t.ends_with('$') {
            t = t[1..t.len() - 1].trim();
        } else {
            break;
        }
    }
    t.to_string()
}

/// 带缓存的公式排版结果：同一源码 + 字号只排版/加载字体一次。
pub(crate) fn rendered_formula(tex: &str, font_size: f32) -> Option<Arc<RenderedMath>> {
    let tex = clean_latex_source(tex);
    if tex.is_empty() {
        return None;
    }
    let size_key = (font_size.clamp(6.0, 96.0) * 10.0).round() as u32;
    static CACHE: OnceLock<Mutex<HashMap<(String, u32), Option<Arc<RenderedMath>>>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (tex.clone(), size_key);
    if let Some(hit) = cache.lock().unwrap().get(&key) {
        return hit.clone();
    }
    let rendered = render_formula(&tex, font_size, MathDisplay::Display).map(Arc::new);
    cache.lock().unwrap().insert(key, rendered.clone());
    rendered
}

/// 按公式实际排版尺寸计算节点大小（四周留白）。
pub fn formula_node_size(tex: &str, font_size: f32) -> (f32, f32) {
    let font_size = if font_size > 0.0 {
        font_size
    } else {
        FORMULA_FONT_SIZE
    };
    let Some(r) = rendered_formula(tex, font_size) else {
        return (168.0, 64.0);
    };
    let w = (r.size.x + 40.0).max(120.0).min(1200.0);
    let h = (r.size.y + 28.0).max(56.0).min(800.0);
    (w, h)
}

/// 在节点矩形内居中绘制公式（按画布缩放与主题文字色实时渲染）。
pub(crate) fn draw_formula(
    painter: &egui::Painter,
    rect: Rect,
    source: &str,
    node: &crate::ArchNode,
    style: &ArchitectureStyle,
    zoom: f32,
) {
    let font_size = node.style.font_size.unwrap_or(FORMULA_FONT_SIZE);
    let Some(rendered) = rendered_formula(source, font_size) else {
        return;
    };
    let scale = zoom.clamp(0.25, 4.0);
    let size = rendered.size * scale;
    let origin = rect.center() - size * 0.5;
    let color = node
        .style
        .text_color
        .unwrap_or_else(|| mix(style.background, style.text, 0.9));
    let ppp = painter.ctx().pixels_per_point();
    let shapes = transform_shapes(&rendered.shapes, origin, scale, color, ppp);
    painter.extend(shapes);
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        255,
    )
}

fn svg_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// 公式转 SVG：把排版后的 epaint 网格三角面按颜色合并成 `<path>`。
pub(crate) fn formula_svg(
    source: &str,
    rect: Rect,
    node: &crate::ArchNode,
    style: &ArchitectureStyle,
) -> String {
    let font_size = node.style.font_size.unwrap_or(FORMULA_FONT_SIZE);
    let Some(rendered) = rendered_formula(source, font_size) else {
        return String::new();
    };
    let origin = rect.center() - rendered.size * 0.5;
    let color = node
        .style
        .text_color
        .unwrap_or_else(|| mix(style.background, style.text, 0.9));
    let shapes = transform_shapes(&rendered.shapes, origin, 1.0, color, 1.0);
    let mut paths: BTreeMap<[u8; 4], String> = BTreeMap::new();
    for shape in &shapes {
        let Shape::Mesh(mesh) = shape else {
            continue;
        };
        for tri in mesh.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let (Some(va), Some(vb), Some(vc)) = (
                mesh.vertices.get(a),
                mesh.vertices.get(b),
                mesh.vertices.get(c),
            ) else {
                continue;
            };
            let key = [va.color.r(), va.color.g(), va.color.b(), va.color.a()];
            let d = paths.entry(key).or_default();
            d.push_str(&format!(
                "M{:.2},{:.2}L{:.2},{:.2}L{:.2},{:.2}Z",
                va.pos.x, va.pos.y, vb.pos.x, vb.pos.y, vc.pos.x, vc.pos.y
            ));
        }
    }
    let mut out = String::new();
    for (key, d) in paths {
        let c = Color32::from_rgba_unmultiplied(key[0], key[1], key[2], key[3]);
        let opacity = if key[3] < 255 {
            format!(" fill-opacity=\"{:.3}\"", key[3] as f32 / 255.0)
        } else {
            String::new()
        };
        out.push_str(&format!(
            "<path d=\"{d}\" fill=\"{}\"{opacity}/>",
            svg_hex(c)
        ));
    }
    out
}
