//! 列表层级、编号、预设样式标记的绘制，以及行内公式的美化。

use super::*;
use egui::{Shape, pos2, vec2};
use markd_core::theme::ThemeKind;

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// 列表最多支持四级：一级到四级分别使用不同的标记视觉。
pub const MAX_LIST_LEVELS: usize = 4;
/// 每级列表的视觉缩进（px），让四级层级清晰、排布规整。
pub const LIST_LEVEL_SPACING_PX: f32 = 22.0;
/// 源码里每级列表的标准缩进空格数。
pub const LIST_INDENT_STEP: usize = 2;
/// 四级列表允许的最大原始缩进空格数（三级缩进 6 个空格）。
pub const MAX_LIST_INDENT: usize = (MAX_LIST_LEVELS - 1) * LIST_INDENT_STEP;

/// 列表的嵌套层级：按前导空格估算（2 空格一层，1 空格也算一层），
/// 超过四级时归入第四级，所有渲染与编辑路径共用同一口径。
pub fn list_level(indent: usize) -> usize {
    indent.div_ceil(LIST_INDENT_STEP).min(MAX_LIST_LEVELS - 1)
}

/// 默认无序嵌套列表的标记左缘位置：一级 0，二~四级按参考页
/// 「父级正文起点 + 每级 22px」排布（21/43/65px）。
pub fn list_indent_px(indent: usize) -> f32 {
    let level = list_level(indent);
    if level == 0 {
        0.0
    } else {
        level as f32 * LIST_LEVEL_SPACING_PX - 1.0
    }
}

/// 参考网页列表标记在正文左缘（`list item` 内容列）的像素排布。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListMarkerPlan {
    pub level: usize,
    /// 标记槽左缘（相对正文左缘）。
    pub marker_left: f32,
    /// 标记槽宽度：标记左缘到正文左缘的整段占位，正文严格从这里开始。
    pub slot_w: f32,
    /// 列表正文第一行的行框高度（参考页 1.85 倍行高）。
    pub line_height: f32,
}

/// 顶层列表的正文缩进，严格对应参考网页各 `data-list` 样式的 `--list-indent`。
pub fn list_top_indent(marker: &str, is_task: bool) -> f32 {
    if is_task {
        return 32.0;
    }
    let style = marker_style(marker).unwrap_or("");
    if is_ordered_marker(marker) {
        match style {
            "none" => 8.0,
            "cn" => 45.0,
            "cn-paren" => 60.0,
            "ar-paren" => 34.0,
            "ar-rparen" => 25.0,
            "circled" => 28.0,
            "alpha-upper" => 30.0,
            "alpha-lower" => 28.0,
            _ => 26.0,
        }
    } else {
        match style {
            "none" => 8.0,
            "square" | "diamond" => 25.0,
            "grid" => 29.0,
            "triangle" => 24.0,
            "check" | "star" | "heart" => 27.0,
            "pin" => 29.0,
            _ => 21.0,
        }
    }
}

/// 计算一个列表项的标记槽与正文起点。三级及以下忽略样式后缀，
/// 按参考页固定四级体系（无序：圆环/菱形/短横；有序：a./i./(1)）排布。
pub fn list_marker_plan(
    theme: &Theme,
    indent: usize,
    marker: &str,
    checked: Option<bool>,
) -> ListMarkerPlan {
    let level = list_level(indent);
    let is_task = checked.is_some();
    let is_ordered = is_ordered_marker(marker);
    let (marker_left, text_left) = if level == 0 {
        (0.0, list_top_indent(marker, is_task))
    } else {
        // 嵌套列表在参考页里从父级正文起点开始，每级缩进 22px。
        // 扁平 Markdown 没有容器节点，按当前列表类型取顶层基准
        // （无序 21 / 有序 26 / 任务 32）还原常见同类型嵌套的 1:1 位置。
        let base = if is_task {
            32.0
        } else if is_ordered {
            26.0
        } else {
            21.0
        };
        (
            base + (level as f32 - 1.0) * LIST_LEVEL_SPACING_PX,
            base + level as f32 * LIST_LEVEL_SPACING_PX,
        )
    };
    ListMarkerPlan {
        level,
        marker_left,
        slot_w: (text_left - marker_left).max(4.0),
        line_height: theme.body * theme.paragraph.lh.max(1.0),
    }
}

/// 参考网页各级列表标记的默认颜色（`--primary` / `--primary-2` / 混合色）；
/// 用户自定义标记颜色时统一使用自定义色。
pub fn list_level_color(theme: &Theme, level: usize, ordered: bool, style: &str) -> Color32 {
    if theme.list_marker_custom {
        return theme.list_marker_color;
    }
    let mix = |a: Color32, b: Color32, t: f32| -> Color32 {
        let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
    };
    let primary = theme.brand_purple();
    let primary2 = theme.brand_purple2();
    let (paper_soft, paper_faint) = match theme.kind {
        ThemeKind::Light => (rgb(91, 102, 128), rgb(138, 148, 172)),
        ThemeKind::Dark => (rgb(170, 180, 207), rgb(120, 132, 163)),
    };
    let level = level.min(MAX_LIST_LEVELS - 1);
    if ordered {
        match level {
            0 => primary,
            1 => primary2,
            2 => mix(primary, paper_soft, 0.32),
            _ => mix(primary, paper_faint, 0.56),
        }
    } else {
        match level {
            // 参考页星标 / 心形是固定彩色，其余顶层预设沿用主色。
            0 => match style {
                "star" => rgb(245, 158, 11),
                "heart" => rgb(244, 63, 94),
                _ => primary,
            },
            1 | 2 => primary2,
            _ => mix(primary, paper_faint, 0.5),
        }
    }
}

/// 已完成任务项的文字与删除线颜色（参考页 `--paper-faint`）。
pub fn list_done_text_color(theme: &Theme) -> Color32 {
    match theme.kind {
        ThemeKind::Light => rgb(138, 148, 172),
        ThemeKind::Dark => rgb(120, 132, 163),
    }
}

fn rounded_square_points(c: Pos2, half: f32, radius: f32, angle: f32) -> Vec<Pos2> {
    let r = radius.clamp(0.0, half);
    let inner = (half - r).max(0.0);
    let corners = [
        (inner, inner),
        (-inner, inner),
        (-inner, -inner),
        (inner, -inner),
    ];
    let start = [0.0f32, 0.5, 1.0, 1.5];
    let (sin, cos) = angle.sin_cos();
    let mut pts = Vec::with_capacity(4 * 6);
    for (ci, (cx, cy)) in corners.iter().enumerate() {
        let a0 = start[ci] * std::f32::consts::PI;
        for k in 0..=5 {
            let a = a0 + k as f32 / 5.0 * std::f32::consts::FRAC_PI_2;
            let px = cx + a.cos() * r;
            let py = cy + a.sin() * r;
            pts.push(pos2(c.x + px * cos - py * sin, c.y + px * sin + py * cos));
        }
    }
    pts
}

/// 画一个列表标记（无序 / 有序），占用固定槽宽，保证正文严格从
/// 参考页 `--list-indent` / 22px 嵌套位置起排。
pub fn paint_list_marker(
    ui: &mut egui::Ui,
    plan: &ListMarkerPlan,
    theme: &Theme,
    marker: &str,
) -> egui::Response {
    let (slot, resp) =
        ui.allocate_exact_size(Vec2::new(plan.slot_w, plan.line_height), Sense::hover());
    let p = ui.painter();
    let level = plan.level;
    let s = theme.list_marker_scale.max(0.1);
    let cy = slot.top() + plan.line_height * 0.5;
    let style = marker_style(marker).unwrap_or("");
    if is_ordered_marker(marker) {
        let color = list_level_color(theme, level, true, style);
        let factor = [1.0, 0.92, 0.88, 0.86][level.min(MAX_LIST_LEVELS - 1)];
        let size = theme.body * factor * s;
        let mut job = LayoutJob::default();
        job.wrap.max_width = f32::INFINITY;
        job.append(
            &ordered_list_marker(marker, level),
            0.0,
            TextFormat {
                font_id: FontId::new(size, FontFamily::Name("markd-bold".into())),
                color,
                line_height: Some(plan.line_height),
                ..Default::default()
            },
        );
        let g = ui.fonts_mut(|f| f.layout_job(job));
        p.galley(slot.left_top(), g, color);
        return resp;
    }
    // 顶层自定义无序样式：沿用弹窗预览的图形，按参考页颜色/缩进渲染。
    if level == 0
        && let Some(style) = marker_style(marker)
        && style != "disc"
    {
        let color = list_level_color(theme, level, false, style);
        let d = ((theme.body * 0.78).clamp(12.0, 18.0) * s).max(4.0);
        let size = d + 2.0;
        let c = pos2(slot.left() + size * 0.5, cy);
        paint_list_glyph(p, c, color, style, size);
        return resp;
    }
    let color = list_level_color(theme, level, false, style);
    match level {
        0 => {
            p.circle_filled(pos2(slot.left() + 3.5 * s, cy), 3.5 * s, color);
        }
        1 => {
            p.circle_stroke(
                pos2(slot.left() + 3.5 * s, cy),
                2.7 * s,
                Stroke::new(1.6 * s, color),
            );
        }
        2 => {
            p.add(Shape::convex_polygon(
                rounded_square_points(
                    pos2(slot.left() + 3.5 * s, cy),
                    3.0 * s,
                    1.6 * s,
                    std::f32::consts::FRAC_PI_4,
                ),
                color,
                Stroke::NONE,
            ));
        }
        _ => {
            p.rect_filled(
                Rect::from_min_size(pos2(slot.left(), cy - 1.4 * s), vec2(9.0 * s, 2.8 * s)),
                1.4 * s,
                color,
            );
        }
    }
    resp
}

fn paint_diagonal_gradient_rounded(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    c0: Color32,
    c1: Color32,
) {
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    // 以圆角矩形 24 点轮廓做三角扇，顶点颜色沿左上 → 右下插值。
    let mut outline = Vec::with_capacity(24);
    let corners = [
        (rect.left() + r, rect.top() + r, std::f32::consts::PI),
        (rect.right() - r, rect.top() + r, 1.5 * std::f32::consts::PI),
        (
            rect.right() - r,
            rect.bottom() - r,
            2.0 * std::f32::consts::PI,
        ),
        (
            rect.left() + r,
            rect.bottom() - r,
            2.5 * std::f32::consts::PI,
        ),
    ];
    for (cx, cy, a0) in corners {
        for k in 0..=5 {
            let a = a0 + k as f32 / 5.0 * std::f32::consts::FRAC_PI_2;
            outline.push(pos2(cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    let diag = (rect.width() + rect.height()).max(1.0);
    let color_at = |pt: Pos2| -> Color32 {
        let t = ((pt.x - rect.left()) + (pt.y - rect.top())) / diag;
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgb(
            mix(c0.r(), c1.r()),
            mix(c0.g(), c1.g()),
            mix(c0.b(), c1.b()),
        )
    };
    let center = rect.center();
    let cc = color_at(center);
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: cc,
    });
    for pt in &outline {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *pt,
            uv: egui::epaint::WHITE_UV,
            color: color_at(*pt),
        });
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    painter.add(Shape::Mesh(mesh.into()));
}

/// 参考网页任务复选框：18px、圆角 6、未完成描边、完成态紫紫渐变 + 白色对勾。
/// 标记大小设置对复选框等比缩放；返回可点击响应。
pub fn paint_task_checkbox(
    ui: &mut egui::Ui,
    plan: &ListMarkerPlan,
    theme: &Theme,
    checked: bool,
    id: egui::Id,
) -> egui::Response {
    let (slot, _) =
        ui.allocate_exact_size(Vec2::new(plan.slot_w, plan.line_height), Sense::hover());
    let s = theme.list_marker_scale.max(0.1);
    let size = 18.0 * s;
    let center = pos2(
        slot.left() + size * 0.5,
        slot.top() + plan.line_height * 0.5,
    );
    let box_rect = Rect::from_center_size(center, Vec2::splat(size));
    let resp = ui
        .interact(box_rect.expand(2.0), id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let radius = (6.0 * s).min(size * 0.5);
    if checked {
        if theme.list_marker_custom {
            p.rect_filled(box_rect, radius, theme.list_marker_color);
        } else {
            paint_diagonal_gradient_rounded(
                p,
                box_rect,
                radius,
                theme.brand_purple(),
                theme.brand_purple2(),
            );
        }
        let k = 11.0 * s / 24.0;
        let map = |x: f32, y: f32| pos2(center.x + (x - 12.0) * k, center.y + (y - 12.0) * k);
        p.add(Shape::line(
            vec![map(20.0, 6.0), map(9.0, 17.0), map(5.0, 12.0)],
            Stroke::new((3.0 * k).max(1.0), Color32::WHITE),
        ));
    } else {
        let (fill, stroke) = match theme.kind {
            ThemeKind::Light => (
                rgb(255, 255, 255),
                Color32::from_rgba_unmultiplied(20, 30, 60, 31),
            ),
            ThemeKind::Dark => (
                rgb(35, 43, 70),
                Color32::from_rgba_unmultiplied(255, 255, 255, 33),
            ),
        };
        let stroke_color = if theme.list_marker_custom {
            theme.list_marker_color
        } else {
            stroke
        };
        p.rect_filled(box_rect, radius, fill);
        p.rect_stroke(
            box_rect,
            radius,
            Stroke::new(1.5 * s, stroke_color),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// 有序列表的显示标记。传统 `1.` / `1)` 保持顶层源数字，
/// 二级用 `a.`、三级用 `i.`、四级用 `(1)`，四级封顶；
/// 带样式 ID 的 `1.:cn` / `1.:multi-cn` 等按预设样式格式化。
pub fn ordered_list_marker(marker: &str, level: usize) -> String {
    let digits: String = marker.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: usize = digits.parse().unwrap_or(1).max(1);
    let level = level.min(MAX_LIST_LEVELS - 1);
    // 参考网页的 `data-list` 样式只作用于顶层容器，嵌套列表固定回到
    // a. / i. / (1)；带样式后缀的嵌套项也按四级体系渲染。
    if level == 0
        && let Some(style) = marker_style(marker)
    {
        return ordered_label_for_style(style, n, level);
    }
    let tail = marker
        .trim_start()
        .chars()
        .skip_while(|c| c.is_ascii_digit())
        .next()
        .filter(|c| *c == '.' || *c == ')')
        .unwrap_or('.');
    match level {
        0 => marker.to_string(),
        1 => format!("{}{tail}", alpha_label(n)),
        2 => format!("{}{tail}", roman_label(n)),
        _ => format!("({n})"),
    }
}

/// 按预设样式 ID 生成第 n 项在当前嵌套层级的编号文字。
fn ordered_label_for_style(style: &str, n: usize, level: usize) -> String {
    let cn = chinese_number(n);
    let ar_dot = format!("{n}.");
    let ar_paren = format!("({n})");
    let cn_dot = format!("{cn}.");
    let cn_paren = format!("({cn})");
    let cn_dun = format!("{cn}、");
    match style {
        "cn" => cn_dot,
        "cn-paren" => cn_paren,
        "ar-paren" => ar_paren,
        "ar-rparen" => format!("{n})"),
        "circled" => circled_number(n),
        "alpha-upper" => format!("{}.", alpha_label(n).to_uppercase()),
        "alpha-lower" => format!("{}.", alpha_label(n)),
        "multi-cn" => match level % 3 {
            0 => cn_dot,
            1 => cn_paren,
            _ => ar_dot,
        },
        "multi-cn-mix" => match level % 3 {
            0 => cn_dot,
            1 => ar_dot,
            _ => ar_paren,
        },
        "multi-paren" => match level % 3 {
            0 => cn_paren,
            1 => ar_dot,
            _ => ar_paren,
        },
        "chapter" => match level % 3 {
            0 => format!("第{cn}章"),
            1 => cn_dun,
            _ => ar_dot,
        },
        // 1. / 1.1. / 1.1.1.
        "decimal" => {
            let segs = level % 3 + 1;
            format!("{}.", vec![n.to_string(); segs].join("."))
        }
        // 1. / 1.1 / 1.1.1
        "decimal-noend" => {
            if level % 3 == 0 {
                ar_dot
            } else {
                let segs = level % 3 + 1;
                vec![n.to_string(); segs].join(".")
            }
        }
        "clauses" => match level % 3 {
            0 => format!("第{cn}章"),
            1 => format!("第{cn}节"),
            _ => format!("第{cn}条"),
        },
        // 一. / 1. / 1.1.
        "mix" => match level % 3 {
            0 => cn_dot,
            1 => ar_dot,
            _ => format!("{n}.{n}."),
        },
        // 1.1 / 1.1.1 / 1.1.1.1
        "multi-decimal" => {
            let segs = level % 3 + 2;
            vec![n.to_string(); segs].join(".")
        }
        "cn-dun-multi" => match level % 3 {
            0 => cn_dun,
            1 => ar_dot,
            _ => ar_paren,
        },
        _ => {
            if level % 3 == 0 {
                ar_dot
            } else if level % 3 == 1 {
                format!("{}.", alpha_label(n))
            } else {
                format!("{}.", roman_label(n))
            }
        }
    }
}

/// 1 → 一、10 → 十、11 → 十一、21 → 二十一、105 → 一百零五。
fn chinese_number(n: usize) -> String {
    const DIGITS: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    const UNITS: [&str; 4] = ["", "十", "百", "千"];
    if n == 0 {
        return "零".to_string();
    }
    if n < 10 {
        return DIGITS[n].to_string();
    }
    if n < 20 {
        let ones = n % 10;
        return if ones == 0 {
            "十".to_string()
        } else {
            format!("十{}", DIGITS[ones])
        };
    }
    if n < 10000 {
        let mut out = String::new();
        let chars: Vec<usize> = n.to_string().bytes().map(|b| (b - b'0') as usize).collect();
        let len = chars.len();
        let mut zero = false;
        for (i, d) in chars.iter().enumerate() {
            let unit = UNITS[len - 1 - i];
            if *d == 0 {
                zero = true;
            } else {
                if zero && !out.is_empty() {
                    out.push('零');
                }
                zero = false;
                out.push_str(DIGITS[*d]);
                out.push_str(unit);
            }
        }
        return out;
    }
    n.to_string()
}

/// 1 → ①、20 → ⑳、21 → ㉑、36 → ㊱；超出常用带圈字符范围时退回 (n)。
fn circled_number(n: usize) -> String {
    match n {
        1..=20 => char::from_u32(0x2460 + (n as u32 - 1))
            .unwrap_or('?')
            .to_string(),
        21..=35 => char::from_u32(0x3251 + (n as u32 - 21))
            .unwrap_or('?')
            .to_string(),
        36..=50 => char::from_u32(0x32B1 + (n as u32 - 36))
            .unwrap_or('?')
            .to_string(),
        _ => format!("({n})"),
    }
}

/// 1 → a、26 → z、27 → aa。
pub(super) fn alpha_label(n: usize) -> String {
    let mut n = n;
    let mut out = Vec::new();
    while n > 0 {
        let r = (n - 1) % 26;
        out.push((b'a' + r as u8) as char);
        n = (n - 1) / 26;
    }
    out.iter().rev().collect()
}

/// 1 → i、4 → iv、9 → ix、14 → xiv。
pub(super) fn roman_label(n: usize) -> String {
    const TABLE: &[(usize, &str)] = &[
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut n = n;
    let mut s = String::new();
    for (v, r) in TABLE {
        while n >= *v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

fn diamond_points(c: Pos2, r: f32) -> Vec<Pos2> {
    vec![
        pos2(c.x, c.y - r),
        pos2(c.x + r, c.y),
        pos2(c.x, c.y + r),
        pos2(c.x - r, c.y),
    ]
}

fn star_points(c: Pos2, outer: f32, inner: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let r = if i % 2 == 0 { outer } else { inner };
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        pts.push(pos2(c.x + a.cos() * r, c.y + a.sin() * r));
    }
    pts
}

/// 预设列表标记的图形参数画法（与列表样式弹窗中的预览保持同一套形状）。
/// `d` 是标记的标称边长（约 12 时与预览等大）；`style` 是样式 ID。
fn paint_list_glyph(painter: &egui::Painter, c: Pos2, color: Color32, style: &str, d: f32) {
    let k = (d / 12.0).max(0.45);
    let stroke = Stroke::new((1.4 * k).max(1.0), color);
    let v = |x: f32, y: f32| pos2(c.x + x * k, c.y + y * k);
    let small_arrow = style == "arrow-small";
    let ak = if small_arrow { 0.72 } else { 1.0 };
    match style {
        "disc" => {
            painter.circle_filled(c, 3.0 * k, color);
        }
        "disc-large" => {
            painter.circle_filled(c, 4.1 * k, color);
        }
        "circle" | "checkbox" => {
            painter.circle_stroke(c, 3.1 * k, stroke);
        }
        "square" | "solid" => {
            painter.rect_filled(
                Rect::from_center_size(c, vec2(5.4 * k, 5.4 * k)),
                0.5,
                color,
            );
        }
        "square-outline" => {
            painter.rect_stroke(
                Rect::from_center_size(c, vec2(5.8 * k, 5.8 * k)),
                0.5,
                stroke,
                egui::StrokeKind::Outside,
            );
        }
        "diamond" | "diamond2" => {
            painter.add(Shape::convex_polygon(
                diamond_points(c, 4.2 * k),
                color,
                Stroke::NONE,
            ));
        }
        "diamond-outline" => {
            painter.add(Shape::line(diamond_points(c, 4.2 * k), stroke));
            painter.line_segment([v(-4.2, 0.0), v(0.0, -4.2)], stroke);
        }
        "diamond-dots" => {
            for (dx, dy) in [(-2.6, -2.6), (2.6, -2.6), (-2.6, 2.6), (2.6, 2.6)] {
                painter.add(Shape::convex_polygon(
                    diamond_points(v(dx, dy), 1.5 * k),
                    color,
                    Stroke::NONE,
                ));
            }
        }
        "arrow" | "arrow-small" | "triangle" => {
            painter.add(Shape::convex_polygon(
                vec![
                    v(4.5 * ak, 0.0),
                    v(-3.0 * ak, -3.8 * ak),
                    v(-3.0 * ak, 3.8 * ak),
                ],
                color,
                Stroke::NONE,
            ));
        }
        "triangle-outline" => {
            painter.add(Shape::line(
                vec![v(4.2, 0.0), v(-2.8, -3.6), v(-2.8, 3.6), v(4.2, 0.0)],
                stroke,
            ));
        }
        "chevron" | "chevron-right" => {
            painter.line_segment([v(-2.8, -4.2), v(2.2, 0.0)], stroke);
            painter.line_segment([v(2.2, 0.0), v(-2.8, 4.2)], stroke);
        }
        "check" | "check2" | "check-mark" => {
            painter.line_segment([v(-4.4, 0.0), v(-1.2, 3.4)], stroke);
            painter.line_segment([v(-1.2, 3.4), v(4.8, -4.0)], stroke);
        }
        "star" => {
            painter.add(Shape::convex_polygon(
                star_points(c, 5.4 * k, 2.4 * k),
                color,
                Stroke::NONE,
            ));
        }
        "star-outline" => {
            let mut pts = star_points(c, 5.2 * k, 2.3 * k);
            pts.push(pts[0]);
            painter.add(Shape::line(pts, stroke));
        }
        "heart" | "heart-outline" => {
            let filled = style == "heart";
            let a = v(-2.2, -1.7);
            let b = v(2.2, -1.7);
            if filled {
                painter.circle_filled(a, 2.4 * k, color);
                painter.circle_filled(b, 2.4 * k, color);
                painter.add(Shape::convex_polygon(
                    vec![v(-4.3, -0.3), v(4.3, -0.3), v(0.0, 5.2)],
                    color,
                    Stroke::NONE,
                ));
            } else {
                painter.circle_stroke(a, 2.35 * k, stroke);
                painter.circle_stroke(b, 2.35 * k, stroke);
                painter.line_segment([v(-4.25, 0.0), v(0.0, 5.2)], stroke);
                painter.line_segment([v(4.25, 0.0), v(0.0, 5.2)], stroke);
            }
        }
        "hash" => {
            painter.line_segment([v(-2.3, -4.6), v(-1.3, 4.6)], stroke);
            painter.line_segment([v(1.8, -4.6), v(2.8, 4.6)], stroke);
            painter.line_segment([v(-4.5, -1.8), v(4.5, -1.8)], stroke);
            painter.line_segment([v(-4.5, 1.8), v(4.5, 1.8)], stroke);
        }
        "crown" => {
            painter.add(Shape::convex_polygon(
                vec![
                    v(-5.0, 3.2),
                    v(-5.5, -3.2),
                    v(-2.2, 0.0),
                    v(0.0, -4.4),
                    v(2.2, 0.0),
                    v(5.5, -3.2),
                    v(5.0, 3.2),
                ],
                color,
                Stroke::NONE,
            ));
        }
        "pin" => {
            painter.circle_filled(v(0.0, -1.6), 2.9 * k, color);
            painter.add(Shape::convex_polygon(
                vec![v(-2.6, 0.1), v(2.6, 0.1), v(0.0, 5.2)],
                color,
                Stroke::NONE,
            ));
            painter.circle_filled(v(0.0, -1.6), 1.1 * k, Color32::WHITE);
        }
        "flower" => {
            for (dx, dy) in [(0.0, -3.2), (3.2, 0.0), (0.0, 3.2), (-3.2, 0.0)] {
                painter.circle_filled(v(dx, dy), 1.6 * k, color);
            }
            painter.circle_filled(c, 1.4 * k, color);
        }
        "asterisk" => {
            for i in 0..3 {
                let a = i as f32 * std::f32::consts::PI / 3.0;
                let dx = a.cos() * 4.8 * k;
                let dy = a.sin() * 4.8 * k;
                painter.line_segment([pos2(c.x - dx, c.y - dy), pos2(c.x + dx, c.y + dy)], stroke);
            }
        }
        "dots" => {
            for (dx, dy) in [
                (-3.2, -3.2),
                (3.2, -3.2),
                (-3.2, 3.2),
                (3.2, 3.2),
                (0.0, 0.0),
            ] {
                painter.circle_filled(v(dx, dy), 1.35 * k, color);
            }
        }
        // 参考页列表样式「点阵」：⠿ 的 2×3 圆点阵。
        "grid" => {
            for dy in [-3.2, 0.0, 3.2] {
                for dx in [-2.0, 2.0] {
                    painter.circle_filled(v(dx, dy), 1.05 * k, color);
                }
            }
        }
        "dot" => {
            painter.circle_filled(c, 3.0 * k, color);
        }
        // 参考页「无」样式：不画标记，只保留极窄缩进。
        "none" => {}
        _ => {
            painter.circle_filled(c, 3.0 * k, color);
        }
    }
}

/// 无序列表标记：四级分别使用同尺寸外框的实心圆、空心圆环、菱形、
/// 圆角短横（传统 `-` 标记），层级不同但视觉重量与占位一致。
pub fn draw_list_bullet(ui: &mut egui::Ui, level: usize, color: Color32, d: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(d + 2.0), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    match level.min(MAX_LIST_LEVELS - 1) {
        0 => {
            p.circle_filled(c, d * 0.5, color);
        }
        1 => {
            // 空心环比实心圆略收一点，描边外缘仍落在与实心圆相同的直径内。
            let stroke_w = (d * 0.16).clamp(1.2, 2.0);
            p.circle_stroke(
                c,
                (d * 0.5 - stroke_w * 0.5).max(1.5),
                Stroke::new(stroke_w, color),
            );
        }
        2 => {
            let h = d * 0.5;
            p.add(Shape::convex_polygon(
                vec![
                    pos2(c.x, c.y - h),
                    pos2(c.x + h, c.y),
                    pos2(c.x, c.y + h),
                    pos2(c.x - h, c.y),
                ],
                color,
                Stroke::NONE,
            ));
        }
        _ => {
            let h = (d * 0.3).max(2.2);
            p.rect_filled(
                Rect::from_center_size(c, vec2(d, h)),
                (h * 0.5).min(2.5),
                color,
            );
        }
    }
}

/// 画一个指定样式 ID 的无序列表标记（`-:square` 的 `square` 等）。
pub fn draw_list_bullet_style(
    ui: &mut egui::Ui,
    style: &str,
    _level: usize,
    color: Color32,
    d: f32,
) {
    let size = (d + 2.0).max(6.0);
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_list_glyph(ui.painter(), r.center(), color, style, size);
}

/// 画一个自定义任务列表标记并返回可点击响应；默认复选框仍走原生 checkbox。
pub fn task_list_marker(
    ui: &mut egui::Ui,
    style: &str,
    checked: bool,
    color: Color32,
    d: f32,
) -> egui::Response {
    let size = (d + 2.0).max(8.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let c = r.center();
    let p = ui.painter();
    let k = size / 12.0;
    if style.is_empty() || style == "checkbox" {
        let box_rect = Rect::from_center_size(c, Vec2::splat(8.0 * size / 12.0));
        let stroke = Stroke::new(1.4, color);
        if checked {
            p.rect_filled(box_rect, 1.2, color);
            let white = Stroke::new(1.3, Color32::WHITE);
            p.line_segment(
                [pos2(c.x - 2.3 * k, c.y), pos2(c.x - 0.5 * k, c.y + 1.8 * k)],
                white,
            );
            p.line_segment(
                [
                    pos2(c.x - 0.5 * k, c.y + 1.8 * k),
                    pos2(c.x + 2.6 * k, c.y - 2.0 * k),
                ],
                white,
            );
        } else {
            p.rect_stroke(box_rect, 1.2, stroke, egui::StrokeKind::Outside);
        }
    } else if style == "dot" {
        // 参考页「圆点」任务样式：未完成空心圆，完成时实心圆内留白点（不再叠对勾）。
        if checked {
            p.circle_filled(c, 3.3 * k, color);
            p.circle_filled(c, 1.35 * k, Color32::WHITE);
        } else {
            p.circle_stroke(c, 3.3 * k, Stroke::new((1.4 * k).max(1.0), color));
        }
    } else {
        paint_list_glyph(p, c, color, style, size);
        // 参考页里轻盈对勾 / 星 / 心 / 定位本身已是标记符号，完成态不再叠一层对勾。
        let overlay = checked
            && matches!(
                style,
                "square-outline" | "circle" | "diamond-outline" | "square" | "solid" | "disc"
            );
        if overlay {
            let check = Stroke::new(1.2, theme_check_color(color));
            p.line_segment(
                [pos2(c.x - 2.6 * k, c.y), pos2(c.x - 0.6 * k, c.y + 2.0 * k)],
                check,
            );
            p.line_segment(
                [
                    pos2(c.x - 0.6 * k, c.y + 2.0 * k),
                    pos2(c.x + 2.8 * k, c.y - 2.2 * k),
                ],
                check,
            );
        }
    }
    resp
}

/// 给勾选叠加层选一个与标记区分得开的颜色：标记是深色时用白，浅色时用深灰。
fn theme_check_color(marker: Color32) -> Color32 {
    let l = marker.r() as u32 + marker.g() as u32 + marker.b() as u32;
    if l > 390 {
        Color32::from_rgb(60, 60, 60)
    } else {
        Color32::WHITE
    }
}
