//! 工具条参考图标：直接复用参考页 `markdown-toolbar.html` 的 SVG 图标定义，
//! 由 Rust 侧的轻量路径解析器转成 egui/glow 的矢量折线绘制。
//!
//! 用于「开始 / 插入 / 高级（行内代码/代码块/代码组、行内/代码块/化学公式）/ 视图」等选项卡，其余图标仍走原有 `toolbar_icon`。

use egui::text::LayoutJob;
use egui::text::TextFormat;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// 参考页 `.tool svg { width:20px; height:20px; }`，viewBox 24、stroke-width 2。
const ICON_BOX: f32 = 20.0;
const VIEW_BOX: f32 = 24.0;
const STROKE_W: f32 = 2.0;

/// 下划线按钮 U 图标底线的颜色（设置 → 编辑器 →「下划线颜色」）。
/// 存在 egui Context 的临时数据里：设置页改色 → `apply_config` 写入 → 下一帧
/// 工具条图标立刻按新颜色重画，形成实时预览。
pub(super) fn underline_accent(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp::<Color32>(egui::Id::unique("markd_underline_accent")))
        .unwrap_or(Color32::from_rgb(0x11, 0x18, 0x27))
}

/// 写入下划线图标的底线颜色（同时请求重绘让工具条立刻同步）。
pub(super) fn set_underline_accent(ctx: &egui::Context, color: Color32) {
    let changed = underline_accent(ctx) != color;
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("markd_underline_accent"), color));
    // 只在颜色真的变化时请求重绘：这个方法每帧都会同步一次，不能每帧都催重绘。
    if changed {
        ctx.request_repaint();
    }
}

#[derive(Clone, Debug)]
enum Op {
    /// 一段描边折线；`closed` 表示路径以 `Z/z` 闭合或来自矩形。
    Path { points: Vec<Pos2>, closed: bool },
    /// `<circle>`：描边圆；`filled` 表示 `fill="currentColor" stroke="none"` 的实心圆。
    Circle { center: Pos2, r: f32, filled: bool },
}

/// 参考页里三个选项卡用到的全部 SVG 图标（`I.xxx` 原样拷贝）。
fn svg_source(name: &str) -> Option<&'static str> {
    Some(match name {
        "nav" => r#"<path d="M4 6h16M4 12h16M4 18h10"/>"#,
        "fold_titles" => r#"<path d="m7 14 5-5 5 5"/><path d="m7 19 5-5 5 5"/>"#,
        "fold_titles_open" => r#"<path d="m7 10 5 5 5-5"/><path d="m7 5 5 5 5-5"/>"#,
        "high" => {
            r#"<path d="m9 11-6 6v3h9l3-3"/><path d="m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4"/>"#
        }
        "list" => {
            r#"<path d="M8 6h13M8 12h13M8 18h13"/><circle cx="3.5" cy="6" r="1"/><circle cx="3.5" cy="12" r="1"/><circle cx="3.5" cy="18" r="1"/>"#
        }
        "quote" => r#"<path d="M7 7h4v6c0 2-1 3-3 3"/><path d="M15 7h4v6c0 2-1 3-3 3"/>"#,
        "ai" => {
            // 参考页 `I.ai`：开始页「AI助手」与 AI 页能力按钮共用同一枚双星光图标。
            r#"<path d="M10.5 2.8c.9 4.5 2.9 6.5 7.4 7.4-4.5.9-6.5 2.9-7.4 7.4-.9-4.5-2.9-6.5-7.4-7.4 4.5-.9 6.5-2.9 7.4-7.4z"/><path d="M18.8 14.2c.4 2 1.3 2.9 3.3 3.3-2 .4-2.9 1.3-3.3 3.3-.4-2-1.3-2.9-3.3-3.3 2-.4 2.9-1.3 3.3-3.3z"/>"#
        }
        "image" => {
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="8.5" cy="8.5" r="1.5"/><path d="M21 15l-5-5L5 21"/>"#
        }
        "link" => {
            r#"<path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.5 1.5"/><path d="M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.5-1.5"/>"#
        }
        "anchor" => {
            r#"<circle cx="12" cy="5" r="2.5"/><path d="M12 7.5V21M5 12H2a10 10 0 0 0 20 0h-3"/>"#
        }
        "bookmark" => r#"<path d="M19 21l-7-5-7 5V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z"/>"#,
        // 参考页 `I.embed`：左右方括号 + 中间右箭头（块引用）。
        "embed" => {
            r#"<path d="M8 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3"/><path d="M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3"/><path d="M9 12h6M12.5 9l3 3-3 3"/>"#
        }
        "emoji" => {
            r#"<circle cx="12" cy="12" r="9"/><path d="M8.4 14.2c.9 1.4 2.1 2.2 3.6 2.2s2.7-.8 3.6-2.2"/><circle cx="9.2" cy="9.6" r="1" fill="currentColor" stroke="none"/><circle cx="14.8" cy="9.6" r="1" fill="currentColor" stroke="none"/>"#
        }
        "video" => {
            r#"<rect x="2" y="5" width="14" height="14" rx="2"/><path d="M16 10l5-3v10l-5-3z"/>"#
        }
        "file" => {
            r#"<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/>"#
        }
        "live" => {
            r#"<rect x="3" y="4" width="18" height="15.6" rx="3.4"/><path d="M3 9h18M9 9v10.6"/><path d="M13.5 10.1l-2.3 4.1h2.1l-.5 3.7 2.6-4.4h-2.1l.2-3.4z" fill="currentColor" stroke="none"/>"#
        }
        "table" => {
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18M3 15h18M9 3v18"/>"#
        }
        "hr" => r#"<path d="M3 12h18M7 6h10M7 18h10"/>"#,
        "newline" => r#"<polyline points="9 10 4 15 9 20"/><path d="M20 4v7a4 4 0 0 1-4 4H4"/>"#,
        "comment" => r#"<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>"#,
        "code" => r#"<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>"#,
        "meta" => {
            r#"<rect x="3.5" y="3" width="17" height="18" rx="3.2"/><path d="M3.5 8.2h17"/><path d="M6.8 5.6h2.4M12 5.6h5.2"/><path d="M7.2 12h2.6M12.6 12h4.2M7.2 16h3.4M14.6 16h2.2"/>"#
        }
        "code_block" => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><polyline points="9 9 7 12 9 15"/><polyline points="15 9 17 12 15 15"/>"#
        }
        "code_group" => {
            r#"<rect x="7" y="7" width="14" height="14" rx="2"/><path d="M3 17V5a2 2 0 0 1 2-2h12"/>"#
        }
        "alert" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 8v4M12 16h.01"/>"#,
        "focus" => {
            r#"<path d="M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M16 21h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3"/>"#
        }
        "typewriter" => {
            r#"<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/>"#
        }
        "eye" => {
            r#"<path d="M1 12s4-7 11-7 11 7 11 7-4 7-11 7-11-7-11-7z"/><circle cx="12" cy="12" r="3"/>"#
        }
        // 阅读视图：翻开的书（Lucide book-open 轮廓）。
        "book" => {
            r#"<path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z"/><path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"/>"#
        }
        // 块加号菜单「Mermaid」：上方节点 → 分支 → 下方节点（Lucide workflow 轮廓）。
        "diagram" => {
            r#"<rect x="3" y="3" width="8" height="8" rx="2"/><path d="M7 11v4a2 2 0 0 0 2 2h4"/><rect x="13" y="13" width="8" height="8" rx="2"/>"#
        }
        "maximize" => {
            r#"<path d="M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M16 21h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3"/>"#
        }
        "margin" => {
            // 页面外框 + 左右两条版心边线 + 中间的正文线：表示调节左右边距。
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M8 8v8M16 8v8"/><path d="M10.5 12h3"/>"#
        }
        // 公式识别：取景扫描框四角 + 中间 Σ，表示从截图/图片识别公式。
        "formula_ocr" => {
            r#"<path d="M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M16 21h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3"/><path d="M9.2 8.2h5.8l-3.3 3.8 3.3 3.8H9.2"/>"#
        }
        // 参考页化学公式按钮的烧瓶图标（原样拷贝 `ICON.flask`）。
        "chem_formula" => {
            r#"<path d="M9 3h6M10 3v6.1L5.1 18.3A1.6 1.6 0 0 0 6.5 20.7h11a1.6 1.6 0 0 0 1.4-2.4L14 9.1V3"/><path d="M7.4 15.2h9.2"/><circle cx="10.4" cy="17.4" r=".7" fill="currentColor" stroke="none"/><circle cx="13.7" cy="18" r=".5" fill="currentColor" stroke="none"/>"#
        }
        _ => return None,
    })
}

/// 画一个参考页图标；返回 `true` 表示已认领并绘制。
pub(super) fn paint_reference_icon(
    painter: &egui::Painter,
    rect: Rect,
    fg: Color32,
    name: &str,
) -> bool {
    if let Some(short) = name.strip_prefix("ref_") {
        if paint_text_or_svg(painter, rect, fg, short) {
            return true;
        }
    }
    false
}

fn paint_text_or_svg(painter: &egui::Painter, rect: Rect, fg: Color32, short: &str) -> bool {
    let ppp = painter.ctx().pixels_per_point();
    // 图标外框与字形落点都吸附到物理像素：H1/B 这类文字图标悬停上浮时中心是小数，
    // 不吸附会让 18pt 粗体笔画跨像素发虚。
    let icon_box = super::paint::snap_rect_to_pixels(
        Rect::from_center_size(rect.center(), Vec2::splat(ICON_BOX)),
        ppp,
    );
    let bold = FontFamily::Name("markd-bold".into());
    let text =
        |content: &str, size: f32, italic: bool, underline: bool, strike: bool, spacing: f32| {
            let mut job = LayoutJob::default();
            let stroke = Stroke::new(1.0, fg);
            job.append(
                content,
                0.0,
                TextFormat {
                    font_id: FontId::new(size, bold.clone()),
                    color: fg,
                    italics: italic,
                    underline: if underline { stroke } else { Stroke::NONE },
                    strikethrough: if strike { stroke } else { Stroke::NONE },
                    extra_letter_spacing: spacing,
                    ..Default::default()
                },
            );
            let galley = painter.layout_job(job);
            let pos = Align2::CENTER_CENTER
                .align_size_within_rect(galley.size(), icon_box)
                .min;
            let pos = super::paint::snap_pos_to_pixels(pos, ppp);
            painter.galley(pos, galley, fg);
        };

    match short {
        "p" => text("P", 18.0, false, false, false, 0.0),
        "h1" => text("H1", 18.0, false, false, false, 0.0),
        "h2" => text("H2", 18.0, false, false, false, 0.0),
        "h3" => text("H3", 18.0, false, false, false, 0.0),
        "h4" => text("H4", 18.0, false, false, false, 0.0),
        "h5" => text("H5", 18.0, false, false, false, 0.0),
        "h6" => text("H6", 18.0, false, false, false, 0.0),
        "b" => text("B", 18.0, false, false, false, 0.0),
        "u" => {
            // 参考页下划线图标：U 本体用前景色，底线单独用设置里的下划线颜色
            // （`stroke-width:2.3`），换色后工具栏 U 图标底线同步变色。
            let body = parsed_icon("__u_body", r#"<path d="M7 4.5v6.7a5 5 0 0 0 10 0V4.5"/>"#);
            let line = parsed_icon("__u_line", r#"<path d="M6.4 19.2h11.2"/>"#);
            paint_geometry_w(painter, icon_box, fg, &body, STROKE_W);
            paint_geometry_w(
                painter,
                icon_box,
                underline_accent(painter.ctx()),
                &line,
                2.3,
            );
        }
        "i" => text("I", 18.0, true, false, false, 0.0),
        "s" => text("S", 18.0, false, false, true, 0.0),
        "color" => {
            text("A", 18.0, false, false, false, 0.0);
            // `.tool.color .swatch`：14×3、圆角 1.5、底边比图标框多出 1px。
            let swatch = Rect::from_min_size(
                Pos2::new(icon_box.center().x - 7.0, icon_box.bottom() - 2.0),
                Vec2::new(14.0, 3.0),
            );
            painter.rect_filled(
                swatch,
                egui::CornerRadius::same(2),
                Color32::from_rgb(0xf4, 0x3f, 0x5e),
            );
        }
        "fn" => text("FN", 13.0, false, false, false, 0.0),
        "toc" => text("TOC", 11.0, false, false, false, 0.5),
        // 参考页公式三按钮里的数学文字图标：x²（15px / 700）与 ∑（20px / 600）。
        "inline_formula" => text("x²", 15.0, false, false, false, -0.3),
        "block_formula" => text("∑", 20.0, false, false, false, 0.0),
        "tag" => {
            // 参考页标签按钮图标：等宽粗体井号 `#`（18px, 字重 800）。
            let mut job = LayoutJob::default();
            job.append(
                "#",
                0.0,
                TextFormat {
                    font_id: FontId::new(18.0, FontFamily::Name("markd-code-bold".into())),
                    color: fg,
                    extra_letter_spacing: 0.0,
                    ..Default::default()
                },
            );
            let galley = painter.layout_job(job);
            let mut pos = Align2::CENTER_CENTER
                .align_size_within_rect(galley.size(), icon_box)
                .min;
            pos.y -= 0.5;
            let pos = super::paint::snap_pos_to_pixels(pos, ppp);
            painter.galley(pos, galley, fg);
        }
        _ => {
            let Some(src) = svg_source(short) else {
                return false;
            };
            let geom = parsed_icon(short, src);
            if short == "chem_formula" {
                // 参考页烧瓶 SVG 写的是 `stroke-width="1.8"`，其余线性图标为 2。
                paint_geometry_w(painter, icon_box, fg, &geom, 1.8);
            } else {
                paint_geometry(painter, icon_box, fg, &geom);
            }
        }
    }
    true
}

fn parsed_icon(name: &str, src: &'static str) -> Arc<Vec<Op>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Vec<Op>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(v) = map.get(name) {
            return v.clone();
        }
    }
    let ops = Arc::new(parse_svg(src));
    if let Ok(mut map) = cache.lock() {
        map.insert(name.to_string(), ops.clone());
    }
    ops
}

fn paint_geometry(painter: &egui::Painter, box_rect: Rect, fg: Color32, ops: &[Op]) {
    paint_geometry_w(painter, box_rect, fg, ops, STROKE_W);
}

fn paint_geometry_w(
    painter: &egui::Painter,
    box_rect: Rect,
    fg: Color32,
    ops: &[Op],
    stroke_w: f32,
) {
    // 把 20×20 图标框左缘对齐到物理像素边界：横平竖直的笔画落在整像素行/列上，不发虚。
    let ppp = painter.ctx().pixels_per_point().max(0.1);
    let origin = Pos2::new(
        (box_rect.min.x * ppp).round() / ppp,
        (box_rect.min.y * ppp).round() / ppp,
    );
    let box_rect = Rect::from_min_size(origin, box_rect.size());
    let s = ICON_BOX / VIEW_BOX;
    let map = |p: Pos2| Pos2::new(box_rect.left() + p.x * s, box_rect.top() + p.y * s);
    let stroke = Stroke::new(stroke_w * s, fg);
    for op in ops {
        match op {
            Op::Path { points, closed } => {
                if points.len() < 2 {
                    continue;
                }
                let mut pts: Vec<Pos2> = points.iter().map(|&p| map(p)).collect();
                if *closed {
                    if pts.first() != pts.last() {
                        pts.push(pts[0]);
                    }
                }
                // SVG 规范里所有参考图标都是 `stroke-linecap="round"`、
                // `stroke-linejoin="round"`：折线本身交给 egui，端点与折角补圆点
                // 模拟圆头 / 圆角连接（纯矢量，无位图）。
                let cap_r = stroke.width * 0.5;
                let cap_color = fg;
                if !*closed && !pts.is_empty() {
                    painter.circle_filled(pts[0], cap_r, cap_color);
                    painter.circle_filled(*pts.last().unwrap(), cap_r, cap_color);
                }
                for w in pts.windows(3) {
                    let v0 = w[1] - w[0];
                    let v1 = w[2] - w[1];
                    if v0.length() < 1e-4 || v1.length() < 1e-4 {
                        continue;
                    }
                    let a = v0.normalized();
                    let b = v1.normalized();
                    // 夹角超过 ~25° 的折角才补圆点，避免曲线采样点重复叠圆。
                    if a.dot(b) < 0.9 {
                        painter.circle_filled(w[1], cap_r, cap_color);
                    }
                }
                painter.add(egui::Shape::line(pts, stroke));
            }
            Op::Circle { center, r, filled } => {
                if *filled {
                    painter.circle_filled(map(*center), r * s, fg);
                } else {
                    painter.circle_stroke(map(*center), r * s, stroke);
                }
            }
        }
    }
}

// ============================ SVG 子集解析 ============================

fn parse_svg(src: &str) -> Vec<Op> {
    let mut ops = Vec::new();
    let mut rest = src;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        let tag = tag.trim_end_matches('/').trim();
        let name = tag.split_whitespace().next().unwrap_or("");
        match name {
            "path" => {
                if let Some(d) = attr(tag, "d") {
                    parse_path_data(d, &mut ops);
                }
            }
            "rect" => {
                let x = attr_num(tag, "x").unwrap_or(0.0);
                let y = attr_num(tag, "y").unwrap_or(0.0);
                let w = attr_num(tag, "width").unwrap_or(0.0);
                let h = attr_num(tag, "height").unwrap_or(0.0);
                let rx = attr_num(tag, "rx").unwrap_or(0.0);
                let ry = attr_num(tag, "ry").unwrap_or(rx);
                ops.push(rect_op(x, y, w, h, rx, ry));
            }
            "circle" => {
                let cx = attr_num(tag, "cx").unwrap_or(0.0);
                let cy = attr_num(tag, "cy").unwrap_or(0.0);
                let r = attr_num(tag, "r").unwrap_or(0.0);
                if r > 0.0 {
                    let filled =
                        tag.contains("fill=\"currentColor\"") && tag.contains("stroke=\"none\"");
                    ops.push(Op::Circle {
                        center: Pos2::new(cx, cy),
                        r,
                        filled,
                    });
                }
            }
            "polyline" => {
                if let Some(raw) = attr(tag, "points") {
                    let nums = parse_numbers(raw);
                    let pts = nums
                        .chunks_exact(2)
                        .map(|c| Pos2::new(c[0], c[1]))
                        .collect::<Vec<_>>();
                    if pts.len() >= 2 {
                        ops.push(Op::Path {
                            points: pts,
                            closed: false,
                        });
                    }
                }
            }
            "line" => {
                let x1 = attr_num(tag, "x1").unwrap_or(0.0);
                let y1 = attr_num(tag, "y1").unwrap_or(0.0);
                let x2 = attr_num(tag, "x2").unwrap_or(0.0);
                let y2 = attr_num(tag, "y2").unwrap_or(0.0);
                ops.push(Op::Path {
                    points: vec![Pos2::new(x1, y1), Pos2::new(x2, y2)],
                    closed: false,
                });
            }
            _ => {}
        }
    }
    ops
}

fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let i = tag.find(&needle)? + needle.len();
    let rest = &tag[i..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn attr_num(tag: &str, key: &str) -> Option<f32> {
    attr(tag, key)?.trim().parse().ok()
}

fn parse_numbers(raw: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'-' || b[i] == b'+' || b[i].is_ascii_digit() || b[i] == b'.' {
            let start = i;
            i += 1;
            while i < b.len()
                && (b[i].is_ascii_digit()
                    || b[i] == b'.'
                    || b[i] == b'e'
                    || b[i] == b'E'
                    || ((b[i] == b'-' || b[i] == b'+')
                        && i > start
                        && (b[i - 1] == b'e' || b[i - 1] == b'E')))
            {
                i += 1;
            }
            if let Ok(v) = raw[start..i].parse::<f32>() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn rect_op(x: f32, y: f32, w: f32, h: f32, mut rx: f32, mut ry: f32) -> Op {
    let rw = w * 0.5;
    let rh = h * 0.5;
    if rx <= 0.0 && ry > 0.0 {
        rx = ry;
    }
    if ry <= 0.0 && rx > 0.0 {
        ry = rx;
    }
    rx = rx.min(rw).max(0.0);
    ry = ry.min(rh).max(0.0);
    let mut pts = Vec::new();
    if rx <= 0.0 || ry <= 0.0 {
        pts.extend([
            Pos2::new(x, y),
            Pos2::new(x + w, y),
            Pos2::new(x + w, y + h),
            Pos2::new(x, y + h),
        ]);
    } else {
        // 从左上角开始顺时针画四个圆角；角度按 y 轴向下的屏幕坐标取值。
        let arc = |cx: f32, cy: f32, a0: f32, a1: f32, pts: &mut Vec<Pos2>| {
            let steps = 8;
            for i in 0..=steps {
                let t = a0 + (a1 - a0) * (i as f32 / steps as f32);
                pts.push(Pos2::new(cx + rx * t.cos(), cy + ry * t.sin()));
            }
        };
        let pi = std::f32::consts::PI;
        arc(x + rx, y + ry, pi, 1.5 * pi, &mut pts);
        arc(x + w - rx, y + ry, 1.5 * pi, 2.0 * pi, &mut pts);
        arc(x + w - rx, y + h - ry, 0.0, 0.5 * pi, &mut pts);
        arc(x + rx, y + h - ry, 0.5 * pi, pi, &mut pts);
    }
    Op::Path {
        points: pts,
        closed: true,
    }
}

fn parse_path_data(d: &str, ops: &mut Vec<Op>) {
    let bytes = d.as_bytes();
    let mut i = 0;
    let mut cmd: u8 = 0;
    let mut cur = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    let mut sub: Vec<Pos2> = Vec::new();
    let mut prev_cubic_ctrl: Option<Pos2> = None;

    let skip = |i: &mut usize, b: &[u8]| {
        while *i < b.len() && (b[*i].is_ascii_whitespace() || b[*i] == b',') {
            *i += 1;
        }
    };
    let read_num = |i: &mut usize, b: &[u8]| -> Option<f32> {
        skip(i, b);
        if *i >= b.len() {
            return None;
        }
        let st = *i;
        if b[*i] == b'-' || b[*i] == b'+' {
            *i += 1;
        }
        let mut saw = false;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
            saw = true;
        }
        if *i < b.len() && b[*i] == b'.' {
            *i += 1;
            while *i < b.len() && b[*i].is_ascii_digit() {
                *i += 1;
                saw = true;
            }
        }
        if !saw {
            *i = st;
            return None;
        }
        d[st..*i].parse::<f32>().ok()
    };
    let flush = |ops: &mut Vec<Op>, sub: &mut Vec<Pos2>, closed: bool| {
        if sub.len() >= 2 {
            ops.push(Op::Path {
                points: std::mem::take(sub),
                closed,
            });
        } else {
            sub.clear();
        }
    };

    while i < bytes.len() {
        skip(&mut i, bytes);
        if i >= bytes.len() {
            break;
        }
        let c = bytes[i];
        if c.is_ascii_alphabetic() && !matches!(c, b'e' | b'E') {
            cmd = c;
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                if !sub.is_empty() {
                    if sub.last() != Some(&start) {
                        sub.push(start);
                    }
                    flush(ops, &mut sub, true);
                }
                cur = start;
                prev_cubic_ctrl = None;
                continue;
            }
        }
        match cmd {
            b'M' | b'm' => {
                let Some(x) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y) = read_num(&mut i, bytes) else {
                    break;
                };
                flush(ops, &mut sub, false);
                let p = if cmd == b'm' {
                    Pos2::new(cur.x + x, cur.y + y)
                } else {
                    Pos2::new(x, y)
                };
                cur = p;
                start = p;
                sub.push(p);
                prev_cubic_ctrl = None;
                // M 后续坐标按 L/l 处理。
                cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let Some(x) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y) = read_num(&mut i, bytes) else {
                    break;
                };
                let p = if cmd == b'l' {
                    Pos2::new(cur.x + x, cur.y + y)
                } else {
                    Pos2::new(x, y)
                };
                cur = p;
                sub.push(p);
                prev_cubic_ctrl = None;
            }
            b'H' | b'h' => {
                let Some(x) = read_num(&mut i, bytes) else {
                    break;
                };
                let nx = if cmd == b'h' { cur.x + x } else { x };
                cur = Pos2::new(nx, cur.y);
                sub.push(cur);
                prev_cubic_ctrl = None;
            }
            b'V' | b'v' => {
                let Some(y) = read_num(&mut i, bytes) else {
                    break;
                };
                let ny = if cmd == b'v' { cur.y + y } else { y };
                cur = Pos2::new(cur.x, ny);
                sub.push(cur);
                prev_cubic_ctrl = None;
            }
            b'C' | b'c' => {
                let Some(x1) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y1) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(x2) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y2) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(x) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y) = read_num(&mut i, bytes) else {
                    break;
                };
                let rel = cmd == b'c';
                let base = cur;
                let c1 = if rel {
                    base + Vec2::new(x1, y1)
                } else {
                    Pos2::new(x1, y1)
                };
                let c2 = if rel {
                    base + Vec2::new(x2, y2)
                } else {
                    Pos2::new(x2, y2)
                };
                let end = if rel {
                    base + Vec2::new(x, y)
                } else {
                    Pos2::new(x, y)
                };
                sample_cubic(&mut sub, base, c1, c2, end);
                prev_cubic_ctrl = Some(c2);
                cur = end;
            }
            b'S' | b's' => {
                let Some(x2) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y2) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(x) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y) = read_num(&mut i, bytes) else {
                    break;
                };
                let rel = cmd == b's';
                let base = cur;
                let c1 = match prev_cubic_ctrl {
                    Some(prev) => base + (base - prev),
                    None => base,
                };
                let c2 = if rel {
                    base + Vec2::new(x2, y2)
                } else {
                    Pos2::new(x2, y2)
                };
                let end = if rel {
                    base + Vec2::new(x, y)
                } else {
                    Pos2::new(x, y)
                };
                sample_cubic(&mut sub, base, c1, c2, end);
                prev_cubic_ctrl = Some(c2);
                cur = end;
            }
            b'A' | b'a' => {
                let Some(rx) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(ry) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(rot) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(large) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(sweep) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(x) = read_num(&mut i, bytes) else {
                    break;
                };
                let Some(y) = read_num(&mut i, bytes) else {
                    break;
                };
                let end = if cmd == b'a' {
                    Pos2::new(cur.x + x, cur.y + y)
                } else {
                    Pos2::new(x, y)
                };
                sample_arc(&mut sub, cur, rx, ry, rot, large != 0.0, sweep != 0.0, end);
                cur = end;
                prev_cubic_ctrl = None;
            }
            _ => break,
        }
    }
    flush(ops, &mut sub, false);
}

fn sample_cubic(pts: &mut Vec<Pos2>, p0: Pos2, c1: Pos2, c2: Pos2, p3: Pos2) {
    let steps = 18;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        pts.push(Pos2::new(
            u * u * u * p0.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p3.x,
            u * u * u * p0.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p3.y,
        ));
    }
}

/// SVG 端点参数圆弧 → 中心参数后采样（规范 F.6.5 实现）。
#[allow(clippy::too_many_arguments)]
fn sample_arc(
    pts: &mut Vec<Pos2>,
    p0: Pos2,
    rx_in: f32,
    ry_in: f32,
    rot_deg: f32,
    large_arc: bool,
    sweep: bool,
    p1: Pos2,
) {
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx <= 1e-6 || ry <= 1e-6 || p0 == p1 {
        pts.push(p1);
        return;
    }
    let phi = rot_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = (p0.x - p1.x) * 0.5;
    let dy2 = (p0.y - p1.y) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    if den <= 1e-9 {
        pts.push(p1);
        return;
    }
    let coef = ((num / den).sqrt()) * if large_arc == sweep { -1.0 } else { 1.0 };
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (p0.x + p1.x) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (p0.y + p1.y) * 0.5;

    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1e-9);
        let a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 { -a } else { a }
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let steps = ((delta.abs() / (std::f32::consts::PI / 18.0)).ceil() as usize).max(4);
    for i in 1..=steps {
        let t = theta1 + delta * (i as f32 / steps as f32);
        let (st, ct) = t.sin_cos();
        let x = cx + cos_phi * rx * ct - sin_phi * ry * st;
        let y = cy + sin_phi * rx * ct + cos_phi * ry * st;
        pts.push(Pos2::new(x, y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reference_svg_parses_into_finite_ops() {
        for name in [
            "nav",
            "high",
            "list",
            "quote",
            "ai",
            "image",
            "link",
            "anchor",
            "bookmark",
            "video",
            "file",
            "table",
            "hr",
            "newline",
            "comment",
            "code",
            "meta",
            "code_block",
            "code_group",
            "alert",
            "emoji",
            "focus",
            "typewriter",
            "eye",
            "book",
            "diagram",
            "maximize",
            "margin",
            "formula_ocr",
        ] {
            let src = svg_source(name).unwrap();
            let ops = parse_svg(src);
            assert!(!ops.is_empty(), "{name} 应解析出至少一段路径");
            for op in &ops {
                match op {
                    Op::Path { points, .. } => {
                        assert!(points.len() >= 2, "{name} 路径点不足");
                        assert!(
                            points.iter().all(|p| p.x.is_finite() && p.y.is_finite()),
                            "{name} 出现非有限坐标"
                        );
                    }
                    Op::Circle { center, r, .. } => {
                        assert!(center.x.is_finite() && center.y.is_finite() && *r > 0.0);
                    }
                }
            }
        }
    }
}
