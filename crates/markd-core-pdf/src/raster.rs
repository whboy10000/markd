//! 离屏 egui 栅格器：把自绘图表、思维导图、架构图、Git 图、化学式与 emoji
//! 按编辑器同一套渲染函数画到 RGBA 位图（再嵌入 PDF），保证这些「矢量自绘 UI」
//! 样式与编辑态一致，而不是退回等宽代码或默认图。

use std::collections::HashMap;

use egui::{Color32, Context, Pos2, RawInput, Rect, TextureId, Vec2};
use epaint::{ImageData, Primitive};

use markd_core_theme::theme::Theme;

#[derive(Clone)]
pub struct RasterImage {
    pub width_px: u32,
    pub height_px: u32,
    /// 未压缩 RGBA（straight alpha），供 PDF 嵌入与测试检查。
    pub rgba: Vec<u8>,
    /// 编码后的 PNG 字节，写入 AssetStore。
    pub png: Vec<u8>,
    /// 在 PDF 中占用的逻辑尺寸（pt），宽高比与像素一致。
    pub width_pt: f32,
    pub height_pt: f32,
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .ok()?;
    Some(buf.into_inner())
}

/// 离屏执行一段 egui 绘制并栅格化。返回的 `Rect` 是被使用的逻辑区域（含内容）。
fn rasterize_egui(
    width_pt: f32,
    bg: Color32,
    scale: f32,
    draw: impl FnOnce(&mut egui::Ui) -> Rect,
) -> Option<RasterImage> {
    let width_pt = width_pt.max(32.0);
    let screen_h = 8000.0f32;
    let ctx = Context::default();
    ctx.set_fonts(markd_core_font::fonts::definitions());
    ctx.set_pixels_per_point(scale);

    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(width_pt, screen_h),
        )),
        ..Default::default()
    };
    let mut used_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(width_pt, 80.0));
    let mut draw = Some(draw);
    let out = ctx.run_ui(raw, |ui| {
        ui.set_min_width(width_pt);
        ui.set_max_width(width_pt);
        if let Some(f) = draw.take() {
            used_rect = f(ui);
        }
    });
    let used_h = used_rect.height().max(20.0);
    if used_h > screen_h - 20.0 {
        // 内容超过离屏高度：截断保护，避免申请超大位图。
    }
    let used_h = used_h.min(screen_h - 20.0);
    let w_px = (width_pt * scale).ceil().max(1.0) as u32;
    let h_px = (used_h * scale).ceil().max(1.0) as u32;

    // 收集纹理（字体图集 / 图像）。
    let mut textures: HashMap<TextureId, (usize, usize, Vec<Color32>)> = HashMap::new();
    for (id, deltas) in out.textures_delta.set.iter() {
        for delta in deltas {
            let ImageData::Color(color_img) = &delta.image;
            let (iw, ih) = (color_img.size[0], color_img.size[1]);
            match delta.pos {
                None => {
                    textures.insert(*id, (iw, ih, color_img.pixels.clone()));
                }
                Some([px, py]) => {
                    if let Some((tw, th, buf)) = textures.get_mut(id) {
                        for y in 0..ih {
                            for x in 0..iw {
                                let tx = px + x;
                                let ty = py + y;
                                if tx < *tw && ty < *th {
                                    buf[ty * *tw + tx] = color_img.pixels[y * iw + x];
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out = out;
    out.textures_delta.clear();
    let primitives = ctx.tessellate(out.shapes, scale);
    let mut canvas = vec![[0u8; 4]; (w_px as usize) * (h_px as usize)];
    // 背景预处理：先铺一层透明（PDF 图片本身带背景色，这里直接以 bg 为底色）。
    let bg_pre = premul(bg);
    for px in &mut canvas {
        *px = bg_pre;
    }

    for cp in &primitives {
        let Primitive::Mesh(mesh) = &cp.primitive else {
            continue;
        };
        let tex = textures.get(&mesh.texture_id);
        let clip = cp
            .clip_rect
            .intersect(Rect::from_min_size(Pos2::ZERO, Vec2::new(width_pt, used_h)));
        if !clip.is_positive() {
            continue;
        }
        let clip_px = [
            (clip.min.x * scale).floor().max(0.0) as i32,
            (clip.min.y * scale).floor().max(0.0) as i32,
            (clip.max.x * scale).ceil().min(w_px as f32) as i32,
            (clip.max.y * scale).ceil().min(h_px as f32) as i32,
        ];
        let mut i = 0usize;
        while i + 2 < mesh.indices.len() {
            let idx = [
                mesh.indices[i] as usize,
                mesh.indices[i + 1] as usize,
                mesh.indices[i + 2] as usize,
            ];
            i += 3;
            let (Some(v0), Some(v1), Some(v2)) = (
                mesh.vertices.get(idx[0]),
                mesh.vertices.get(idx[1]),
                mesh.vertices.get(idx[2]),
            ) else {
                continue;
            };
            let p0 = [v0.pos.x * scale, v0.pos.y * scale];
            let p1 = [v1.pos.x * scale, v1.pos.y * scale];
            let p2 = [v2.pos.x * scale, v2.pos.y * scale];
            let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
            if area.abs() < 1e-4 {
                continue;
            }
            let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(clip_px[0] as f32) as i32;
            let max_x = p0[0].max(p1[0]).max(p2[0]).ceil().min(clip_px[2] as f32) as i32;
            let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(clip_px[1] as f32) as i32;
            let max_y = p0[1].max(p1[1]).max(p2[1]).ceil().min(clip_px[3] as f32) as i32;
            let c0 = color_f32(v0.color);
            let c1 = color_f32(v1.color);
            let c2 = color_f32(v2.color);
            let uv0 = [v0.uv.x, v0.uv.y];
            let uv1 = [v1.uv.x, v1.uv.y];
            let uv2 = [v2.uv.x, v2.uv.y];
            for y in min_y..max_y {
                for x in min_x..max_x {
                    let px = x as f32 + 0.5;
                    let py = y as f32 + 0.5;
                    let w0 = ((p1[0] - px) * (p2[1] - py) - (p1[1] - py) * (p2[0] - px)) / area;
                    let w1 = ((p2[0] - px) * (p0[1] - py) - (p2[1] - py) * (p0[0] - px)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -0.0001 || w1 < -0.0001 || w2 < -0.0001 {
                        continue;
                    }
                    let r = c0[0] * w0 + c1[0] * w1 + c2[0] * w2;
                    let g = c0[1] * w0 + c1[1] * w1 + c2[1] * w2;
                    let b = c0[2] * w0 + c1[2] * w1 + c2[2] * w2;
                    let a = c0[3] * w0 + c1[3] * w1 + c2[3] * w2;
                    let u = uv0[0] * w0 + uv1[0] * w1 + uv2[0] * w2;
                    let v = uv0[1] * w0 + uv1[1] * w1 + uv2[1] * w2;
                    let mut src = [r, g, b, a];
                    if let Some((tw, th, buf)) = tex {
                        if *tw > 0 && *th > 0 {
                            let tx = ((u * *tw as f32).floor() as isize).clamp(0, *tw as isize - 1)
                                as usize;
                            let ty = ((v * *th as f32).floor() as isize).clamp(0, *th as isize - 1)
                                as usize;
                            let tc = buf[ty * *tw + tx];
                            let tf = [tc.r() as f32, tc.g() as f32, tc.b() as f32, tc.a() as f32];
                            // 顶点色 * 纹理色（都是 premultiplied alpha）。
                            src = [
                                src[0] * tf[0] / 255.0,
                                src[1] * tf[1] / 255.0,
                                src[2] * tf[2] / 255.0,
                                src[3] * tf[3] / 255.0,
                            ];
                        }
                    }
                    if src[0] <= 0.01 && src[1] <= 0.01 && src[2] <= 0.01 && src[3] <= 0.01 {
                        continue;
                    }
                    if x < 0 || y < 0 || x >= w_px as i32 || y >= h_px as i32 {
                        continue;
                    }
                    let dst = &mut canvas[(y as usize) * (w_px as usize) + (x as usize)];
                    let inv = 1.0 - (src[3] / 255.0);
                    for k in 0..3 {
                        dst[k] = (src[k] + dst[k] as f32 * inv).clamp(0.0, 255.0) as u8;
                    }
                    dst[3] = (src[3] + dst[3] as f32 * inv).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    // 转成 straight alpha RGBA。
    let mut rgba = vec![0u8; (w_px as usize) * (h_px as usize) * 4];
    for (i, p) in canvas.iter().enumerate() {
        let a = p[3];
        if a == 0 {
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[p[0], p[1], p[2], 255]);
        } else {
            let af = a as f32 / 255.0;
            rgba[i * 4] = (p[0] as f32 / af).min(255.0) as u8;
            rgba[i * 4 + 1] = (p[1] as f32 / af).min(255.0) as u8;
            rgba[i * 4 + 2] = (p[2] as f32 / af).min(255.0) as u8;
            rgba[i * 4 + 3] = a;
        }
    }
    let png = encode_png(w_px, h_px, &rgba)?;
    let height_pt = used_h * (w_px as f32 / width_pt) / scale.max(0.1);
    Some(RasterImage {
        width_px: w_px,
        height_px: h_px,
        rgba,
        png,
        width_pt,
        height_pt: height_pt.min(used_h * 1.2),
    })
}

fn premul(c: Color32) -> [u8; 4] {
    let a = c.a() as u32;
    [
        (c.r() as u32 * a / 255) as u8,
        (c.g() as u32 * a / 255) as u8,
        (c.b() as u32 * a / 255) as u8,
        c.a(),
    ]
}

fn color_f32(c: Color32) -> [f32; 4] {
    [c.r() as f32, c.g() as f32, c.b() as f32, c.a() as f32]
}

/// 识别 Mermaid 图表类型（与编辑器相同的首个非空行前缀分类）。
pub fn mermaid_kind(code: &str) -> String {
    let (_, body) = markd_ui_chart::diagram::split_mermaid_frontmatter(code);
    let first = body
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with("%%"))
        .unwrap_or("");
    let lower = first.to_ascii_lowercase();
    let word = lower.split_whitespace().next().unwrap_or("");
    word.trim_end_matches(':').to_string()
}

fn draw_diagram_inner(ui: &mut egui::Ui, kind: &str, code: &str, theme: &Theme) -> Rect {
    use markd_ui_chart::diagram::*;
    let (_, body) = split_mermaid_frontmatter(code);
    let kind = if kind.is_empty() {
        mermaid_kind(code)
    } else {
        kind.to_string()
    };
    let w = (ui.available_width() - 4.0).max(120.0);
    ui.set_min_width(w);
    let resp = if kind.starts_with("mindmap") {
        draw_mindmap(ui, body, theme)
    } else if kind.starts_with("gitgraph") {
        draw_gitgraph_table(ui, body, theme, None).response
    } else if kind.starts_with("architecture") {
        let graph = markd_ui_architecture::ArchitectureGraph::from_source(body);
        let bounds = graph.bounds_or_default();
        let ratio = bounds.height() / bounds.width().max(1.0);
        let height = (w * ratio + 48.0).clamp(180.0, 1600.0);
        let style = markd_ui_architecture::ArchitectureStyle::from_theme(
            theme.bg,
            theme.panel,
            theme.text,
            theme.dim,
            theme.accent,
            theme.border,
            theme.kind.is_dark(),
        );
        markd_ui_architecture::ArchitectureCanvas::draw_readonly(
            ui,
            &graph,
            &style,
            egui::vec2(w, height),
        )
    } else if kind.starts_with("eventmodeling") {
        draw_eventmodeling(ui, body, theme)
    } else if kind.starts_with("ishikawa") {
        draw_ishikawa(ui, body, theme)
    } else if kind.starts_with("usecase") {
        draw_usecase(ui, body, theme)
    } else if kind.starts_with("venn") {
        draw_venn(ui, body, theme)
    } else if kind.starts_with("treeview") {
        draw_treeview(ui, body, theme)
    } else if kind.starts_with("wardley") {
        draw_wardley(ui, body, theme)
    } else if kind.starts_with("json") {
        draw_json(ui, body, theme)
    } else if kind.starts_with("yaml") {
        draw_yaml(ui, body, theme)
    } else if kind.starts_with("pie") {
        draw_pie(ui, body, theme)
    } else if kind.starts_with("sequencediagram") {
        draw_sequence(ui, body, theme)
    } else if kind.starts_with("flowchart") || kind.starts_with("graph") {
        draw_flow(ui, body, theme)
    } else if kind.starts_with("statediagram") {
        draw_flow(ui, body, theme)
    } else if kind.starts_with("classdiagram") {
        let (nodes, edges) = parse_class(body);
        draw_boxes_edges(ui, theme, &nodes, &edges)
    } else if kind.starts_with("erdiagram") {
        let (nodes, edges) = parse_er(body);
        draw_boxes_edges(ui, theme, &nodes, &edges)
    } else if kind.starts_with("gantt") {
        draw_gantt(ui, body, theme)
    } else if kind.starts_with("journey") {
        draw_journey(ui, body, theme)
    } else if kind.starts_with("gitgraph") {
        draw_git(ui, body, theme)
    } else if kind.starts_with("timeline") {
        draw_timeline(ui, body, theme)
    } else if kind.starts_with("quadrantchart") {
        draw_quadrant(ui, body, theme)
    } else if kind.starts_with("xychart") {
        draw_xychart(ui, body, theme)
    } else if kind.starts_with("radar") {
        draw_radar(ui, body, theme)
    } else if kind.starts_with("sankey") {
        draw_sankey(ui, body, theme)
    } else if kind.starts_with("treemap") {
        draw_treemap(ui, body, theme)
    } else if kind.starts_with("c4") {
        draw_c4(ui, body, theme)
    } else if kind.starts_with("block") {
        draw_block(ui, body, theme)
    } else if kind.starts_with("requirement") {
        draw_requirement(ui, body, theme)
    } else if kind.starts_with("packet") {
        draw_packet(ui, body, theme)
    } else if kind.starts_with("kanban") {
        draw_kanban(ui, body, theme)
    } else if kind.starts_with("swimlane") {
        draw_swimlane(ui, body, theme)
    } else if kind.starts_with("cynefin") {
        draw_cynefin(ui, body, theme)
    } else if kind.starts_with("railroad") {
        draw_railroad(ui, body, theme)
    } else {
        // 未知类型：与编辑器一致，按代码保真显示（等宽小字）。
        ui.vertical(|ui| {
            for line in code.lines() {
                ui.label(
                    egui::RichText::new(line)
                        .monospace()
                        .small()
                        .color(theme.dim),
                );
            }
        })
        .response
    };
    resp.rect.expand(4.0)
}

/// 把 Mermaid/原生图表按主题样式栅格化成位图。
pub fn rasterize_diagram(
    kind: &str,
    code: &str,
    width_pt: f32,
    theme: &Theme,
    scale: f32,
) -> Option<RasterImage> {
    let bg = theme.panel;
    let code_owned = code.to_string();
    let kind_owned = kind.to_string();
    let theme_owned = theme.clone();
    let w = width_pt.max(120.0);
    rasterize_egui(w, bg, scale, move |ui| {
        draw_diagram_inner(ui, &kind_owned, &code_owned, &theme_owned)
    })
}

/// 化学公式：直接调用编辑器同一套 `paint_display_chem` 排版后绘制，
/// 条件箭头、上下方标注与编号胶囊样式与编辑态一致。
/// `width_px` 为离屏逻辑宽度（按 0.75 换算到 PDF pt）。
pub fn rasterize_chem(
    latex: &str,
    width_px: f32,
    theme: &Theme,
    scale: f32,
) -> Option<RasterImage> {
    let latex = latex.to_string();
    let theme = theme.clone();
    let bg = theme.code_bg;
    let width = width_px.max(220.0);
    rasterize_egui(width, bg, scale, move |ui| {
        let max_w = ui.available_width().max(1.0);
        match markd_core_math::paint_display_chem(ui, &latex, &theme, max_w) {
            Some(resp) => resp.rect,
            None => Rect::from_min_size(Pos2::ZERO, Vec2::new(max_w, 54.0)),
        }
    })
}

/// 单个 emoji：用包括 Apple Color Emoji / Segoe UI Emoji 的编辑器字体链绘制。
pub fn rasterize_emoji(ch: &str, size_pt: f32, scale: f32) -> Option<RasterImage> {
    let ch = ch.to_string();
    let side = (size_pt * 1.35).max(10.0);
    rasterize_egui(side + 12.0, Color32::TRANSPARENT, scale, move |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::hover());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            &ch,
            egui::FontId::proportional(side * 0.92),
            ui.visuals().text_color(),
        );
        rect
    })
}

pub fn is_emoji_char(c: char) -> bool {
    let u = c as u32;
    (0x1F300..=0x1FAFF).contains(&u)
        || (0x1F000..=0x1F0FF).contains(&u)
        || (0x2600..=0x27BF).contains(&u)
        || (0x1F1E6..=0x1F1FF).contains(&u)
        || matches!(u, 0xFE0F | 0x200D | 0x20E3)
}

pub fn is_wide_emoji_base(c: char) -> bool {
    let u = c as u32;
    (0x1F300..=0x1FAFF).contains(&u) || (0x1F000..=0x1F0FF).contains(&u)
}

/// 把公式渲染出的 epaint Shape 列表转换为 PDF 矢量原语（左上原点相对坐标）。
pub fn shapes_to_prims(
    shapes: &[egui::Shape],
    offset_x: f32,
    offset_y: f32,
) -> Vec<crate::tree::DrawPrim> {
    let mut prims = Vec::new();
    for shape in shapes {
        shape_to_prims(shape, offset_x, offset_y, &mut prims);
    }
    prims
}

fn shape_to_prims(shape: &egui::Shape, ox: f32, oy: f32, out: &mut Vec<crate::tree::DrawPrim>) {
    use crate::tree::{FillRect, Point, Rect, Rgba, StrokeLine, VectorPath};
    match shape {
        egui::Shape::Rect(r) => {
            let fill = Rgba::from_color32(r.fill);
            let sc = r.stroke.color;
            let stroke = if r.stroke.width > 0.0 && sc.a() > 0 {
                Some((Rgba::from_color32(sc), r.stroke.width))
            } else {
                None
            };
            if !fill.is_transparent() || stroke.is_some() {
                out.push(crate::tree::DrawPrim::FillRect(FillRect {
                    rect: Rect::new(
                        r.rect.min.x + ox,
                        r.rect.min.y + oy,
                        r.rect.width(),
                        r.rect.height(),
                    ),
                    color: fill,
                    radius: 0.0,
                    stroke,
                }));
            }
        }
        egui::Shape::LineSegment { points, stroke } => {
            if stroke.width > 0.0 {
                out.push(crate::tree::DrawPrim::StrokeLine(StrokeLine {
                    from: Point::new(points[0].x + ox, points[0].y + oy),
                    to: Point::new(points[1].x + ox, points[1].y + oy),
                    color: Rgba::from_color32(stroke.color),
                    width: stroke.width,
                    dash: vec![],
                }));
            }
        }
        egui::Shape::Path(p) => {
            let pts: Vec<Point> = p
                .points
                .iter()
                .map(|pt| Point::new(pt.x + ox, pt.y + oy))
                .collect();
            if pts.len() < 2 {
                return;
            }
            let pfill = p.fill;
            if pfill.a() > 0 {
                out.push(crate::tree::DrawPrim::VectorPath(VectorPath {
                    contours: vec![pts.clone()],
                    fill: Some(Rgba::from_color32(pfill)),
                    stroke: None,
                    stroke_width: 0.0,
                    closed: p.closed,
                }));
            }
            let psc = color_mode(&p.stroke.color);
            if p.stroke.width > 0.0 && psc.a() > 0 {
                out.push(crate::tree::DrawPrim::VectorPath(VectorPath {
                    contours: vec![pts],
                    fill: None,
                    stroke: Some(Rgba::from_color32(psc)),
                    stroke_width: p.stroke.width,
                    closed: p.closed,
                }));
            }
        }
        egui::Shape::Mesh(mesh) => {
            // Mesh 每个三角形可能有独立颜色（字形轮廓/抗锯齿边）；同色相邻三角形合并为
            // 一个多边形，颜色不同则各自输出三角形，保证公式颜色与矢量边缘正确。
            let mut i = 0usize;
            while i + 2 < mesh.indices.len() {
                let a = &mesh.vertices[mesh.indices[i] as usize];
                let b = &mesh.vertices[mesh.indices[i + 1] as usize];
                let c = &mesh.vertices[mesh.indices[i + 2] as usize];
                i += 3;
                let color = blend_tri_color(a.color, b.color, c.color);
                if color.is_transparent() {
                    continue;
                }
                out.push(crate::tree::DrawPrim::VectorPath(VectorPath {
                    contours: vec![vec![
                        Point::new(a.pos.x + ox, a.pos.y + oy),
                        Point::new(b.pos.x + ox, b.pos.y + oy),
                        Point::new(c.pos.x + ox, c.pos.y + oy),
                    ]],
                    fill: Some(color),
                    stroke: None,
                    stroke_width: 0.0,
                    closed: true,
                }));
            }
        }
        egui::Shape::Vec(v) => {
            for s in v {
                shape_to_prims(s, ox, oy, out);
            }
        }
        egui::Shape::Circle(c) => {
            let n = 20;
            let pts: Vec<Point> = (0..n)
                .map(|k| {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    Point::new(
                        c.center.x + c.radius * a.cos() + ox,
                        c.center.y + c.radius * a.sin() + oy,
                    )
                })
                .collect();
            out.push(crate::tree::DrawPrim::VectorPath(VectorPath {
                contours: vec![pts],
                fill: Some(Rgba::from_color32(c.fill)),
                stroke: None,
                stroke_width: 0.0,
                closed: true,
            }));
        }
        egui::Shape::CubicBezier(cb) => {
            // 采样成折线（公式里极少见，仅兜底）。
            let pts = [cb.points[0], cb.points[1], cb.points[2], cb.points[3]];
            let mut poly = Vec::new();
            for k in 0..=16 {
                let t = k as f32 / 16.0;
                let u = 1.0 - t;
                let x = u * u * u * pts[0].x
                    + 3.0 * u * u * t * pts[1].x
                    + 3.0 * u * t * t * pts[2].x
                    + t * t * t * pts[3].x;
                let y = u * u * u * pts[0].y
                    + 3.0 * u * u * t * pts[1].y
                    + 3.0 * u * t * t * pts[2].y
                    + t * t * t * pts[3].y;
                poly.push(Point::new(x + ox, y + oy));
            }
            out.push(crate::tree::DrawPrim::VectorPath(VectorPath {
                contours: vec![poly],
                fill: None,
                stroke: Some(Rgba::from_color32(color_mode(&cb.stroke.color))),
                stroke_width: cb.stroke.width,
                closed: false,
            }));
        }
        _ => {}
    }
}

fn blend_tri_color(a: Color32, b: Color32, c: Color32) -> crate::tree::Rgba {
    crate::tree::Rgba::rgba(
        (a.r() as u32 + b.r() as u32 + c.r() as u32) as u8 / 3,
        (a.g() as u32 + b.g() as u32 + c.g() as u32) as u8 / 3,
        (a.b() as u32 + b.b() as u32 + c.b() as u32) as u8 / 3,
        ((a.a() as u32 + b.a() as u32 + c.a() as u32) / 3) as u8,
    )
}

fn color_mode(c: &epaint::ColorMode) -> Color32 {
    match c {
        epaint::ColorMode::Solid(c) => *c,
        epaint::ColorMode::UV(_) => Color32::TRANSPARENT,
    }
}
