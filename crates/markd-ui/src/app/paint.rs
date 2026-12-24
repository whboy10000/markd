//! 工具条自绘图标与图标按钮。

use super::*;
use egui::{Align2, FontId};

/// 撤销 / 恢复图标：一段圆弧 + 箭头（WPS 那种弯曲的回退箭头）。
/// right = true 时左右镜像，用于「重做」。
pub(super) fn painter_undo_redo(
    painter: &egui::Painter,
    rect: egui::Rect,
    bg: egui::Color32,
    fg: egui::Color32,
    right: bool,
) {
    painter.rect_filled(rect, egui::CornerRadius::same(4), bg);
    let stroke = egui::Stroke::new(1.5, fg);
    let h = rect.height();
    let c = rect.center() + egui::vec2(0.0, h * 0.08);
    let r = h * 0.21;
    // 圆弧从左下绕到右下（屏幕上就是一条向上的半圆）
    let a0 = std::f32::consts::PI * 0.92;
    let a1 = std::f32::consts::PI * 2.18;
    let mirror = |p: egui::Pos2| {
        if right {
            egui::pos2(2.0 * c.x - p.x, p.y)
        } else {
            p
        }
    };
    let mut pts: Vec<egui::Pos2> = Vec::new();
    let steps = 18;
    for i in 0..=steps {
        let t = a0 + (a1 - a0) * (i as f32 / steps as f32);
        pts.push(mirror(egui::pos2(c.x + r * t.cos(), c.y + r * t.sin())));
    }
    // 箭头画在 a0 那一端，指向圆弧外侧
    let tip_dir = {
        let d = pts[0] - pts[1];
        d.normalized()
    };
    let tip = pts[0] + tip_dir * (r * 0.75);
    let perp = egui::vec2(-tip_dir.y, tip_dir.x) * (r * 0.55);
    painter.add(egui::Shape::convex_polygon(
        vec![tip, pts[0] + perp, pts[0] - perp],
        fg,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::line(pts, stroke));
}

/// 在给定矩形里画一个放大镜：左上偏的圆 + 右下斜柄，圆内留空。
pub(super) fn painter_search_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    bg: egui::Color32,
    fg: egui::Color32,
) {
    painter.rect_filled(rect, egui::CornerRadius::same(4), bg);
    let stroke = egui::Stroke::new(1.8, fg);
    let h = rect.height();
    let r = h * 0.27;
    let c = rect.center() + egui::vec2(-2.0, -2.0);
    painter.circle_stroke(c, r, stroke);
    // 斜柄从圆的右下 45° 处向外伸，长度略大于半径，看起来才像放大镜而不是字母 Q。
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let a = c + egui::vec2(r * d, r * d);
    let b = a + egui::vec2(r * 1.3 * d, r * 1.3 * d);
    painter.line_segment([a, b], stroke);
}

/// Remix Icon v4.9.1 `git-merge-line`（24×24）的描边等价实现。
/// 官方 path 用的是「粗描边轮廓 + 挖空圆点」，本项目的工具条只吃 painter 图元，
/// 因此按同一几何画：三个半径 3 的空心提交点 + 主干竖线 + 两条分支曲线。
/// 原始 path（备查）：
/// `M7.10508 8.78991C7.45179 10.0635 8.61653 11 10 11H14C16.4703 11 18.5222 12.7915 18.9274 15.1461...`
fn paint_git_merge_icon(painter: &egui::Painter, rect: egui::Rect, fg: Color32) {
    let s = rect.width().min(rect.height()) * 0.78 / 24.0;
    let off = egui::vec2(rect.center().x - 12.0 * s, rect.center().y - 12.0 * s);
    let pt = |x: f32, y: f32| egui::pos2(off.x + x * s, off.y + y * s);
    let stroke = egui::Stroke::new(2.0 * s, fg);
    for (x, y) in [(6.0, 6.0), (6.0, 18.0), (18.0, 18.0)] {
        painter.circle_stroke(pt(x, y), 3.0 * s, stroke);
    }
    painter.line_segment([pt(6.0, 9.0), pt(6.0, 15.0)], stroke);
    // 三次贝塞尔细分：与 Remix 官方 path 的两段控制点同走向。
    let curve = |p0: egui::Pos2, p1: egui::Pos2, p2: egui::Pos2, p3: egui::Pos2| {
        (0..=10)
            .map(|i| {
                let t = i as f32 / 10.0;
                let u = 1.0 - t;
                egui::pos2(
                    u * u * u * p0.x
                        + 3.0 * u * u * t * p1.x
                        + 3.0 * u * t * t * p2.x
                        + t * t * t * p3.x,
                    u * u * u * p0.y
                        + 3.0 * u * u * t * p1.y
                        + 3.0 * u * t * t * p2.y
                        + t * t * t * p3.y,
                )
            })
            .collect::<Vec<_>>()
    };
    painter.add(egui::Shape::line(
        curve(pt(7.1, 9.2), pt(8.4, 10.4), pt(8.8, 12.0), pt(10.0, 12.0)),
        stroke,
    ));
    painter.line_segment([pt(10.0, 12.0), pt(14.0, 12.0)], stroke);
    painter.add(egui::Shape::line(
        curve(
            pt(14.0, 12.0),
            pt(16.5, 12.0),
            pt(18.3, 13.6),
            pt(18.3, 15.2),
        ),
        stroke,
    ));
}

/// 工具条的浅色 / 深色配色（胶囊分组、按钮、渐变激活态共用）。
/// 数值对齐参考页 `markdown-toolbar.html` 的最新变量：卡片纯色、胶囊更清爽的
/// 浅蓝灰底，按钮文字/图标改用独立的两级墨色，强调色统一到 #6366f1 系。
#[derive(Clone, Copy)]
pub(super) struct ToolbarPalette {
    pub card: Color32,
    pub card_border: Color32,
    /// 选项卡与工具区之间的 1pt 分隔线（比卡片外框更浅）。
    pub line: Color32,
    pub pill: Color32,
    pub pill_border: Color32,
    /// 胶囊顶部 1px 内高光。
    pub pill_highlight: Color32,
    pub hover_bg: Color32,
    pub hover_ring: Color32,
    pub hover_shadow: Color32,
    pub ink: Color32,
    pub ink_soft: Color32,
    pub muted: Color32,
    pub primary: Color32,
    pub primary2: Color32,
    pub tab_on: Color32,
    pub glow: Color32,
    pub tool_ink: Color32,
    pub tool_label: Color32,
}

impl ToolbarPalette {
    pub fn from_dark(dark: bool) -> Self {
        let rgba = Color32::from_rgba_unmultiplied;
        if dark {
            Self {
                card: rgba(22, 28, 47, 255),
                card_border: rgba(255, 255, 255, 23),
                line: rgba(255, 255, 255, 18),
                pill: rgba(255, 255, 255, 15),
                pill_border: rgba(255, 255, 255, 26),
                pill_highlight: rgba(255, 255, 255, 13),
                hover_bg: rgba(35, 43, 70, 255),
                hover_ring: rgba(139, 147, 255, 97),
                hover_shadow: rgba(0, 0, 0, 153),
                ink: rgba(231, 235, 245, 255),
                ink_soft: rgba(170, 180, 204, 255),
                muted: rgba(107, 119, 150, 255),
                primary: rgba(139, 147, 255, 255),
                primary2: rgba(167, 139, 250, 255),
                tab_on: rgba(165, 176, 255, 255),
                glow: rgba(139, 147, 255, 71),
                tool_ink: rgba(213, 220, 242, 255),
                tool_label: rgba(166, 176, 203, 255),
            }
        } else {
            Self {
                card: rgba(255, 255, 255, 255),
                card_border: rgba(20, 30, 60, 31),
                line: rgba(20, 30, 60, 18),
                pill: rgba(239, 242, 249, 255),
                pill_border: rgba(20, 30, 60, 23),
                pill_highlight: rgba(255, 255, 255, 191),
                hover_bg: rgba(255, 255, 255, 255),
                hover_ring: rgba(99, 102, 241, 77),
                hover_shadow: rgba(99, 102, 241, 105),
                ink: rgba(27, 34, 51, 255),
                ink_soft: rgba(90, 100, 120, 255),
                muted: rgba(154, 163, 184, 255),
                primary: rgba(99, 102, 241, 255),
                primary2: rgba(139, 92, 246, 255),
                tab_on: rgba(99, 102, 241, 255),
                glow: rgba(99, 102, 241, 46),
                tool_ink: rgba(59, 69, 96, 255),
                tool_label: rgba(91, 102, 128, 255),
            }
        }
    }

    pub fn for_ui(ui: &egui::Ui) -> Self {
        Self::from_dark(ui.visuals().dark_mode)
    }
}

/// 工具按钮的竖向内容布局：图标区 + 间距 + 11pt 标签整体居中（对齐参考页紧凑节奏；
/// 盒子本身宽高不变，只收紧内部图标与文字的间距，消除松散发空感）。
const TOOL_ICON_ZONE: f32 = 21.0;
const TOOL_LABEL_SIZE: f32 = 11.0;
const TOOL_CONTENT_GAP: f32 = 6.0;

fn toolbar_content_centers(rect: egui::Rect) -> (egui::Pos2, egui::Pos2) {
    let total = TOOL_ICON_ZONE + TOOL_CONTENT_GAP + TOOL_LABEL_SIZE;
    let top = rect.center().y - total * 0.5;
    let icon = egui::pos2(rect.center().x, top + TOOL_ICON_ZONE * 0.5);
    let label = egui::pos2(
        rect.center().x,
        top + TOOL_ICON_ZONE + TOOL_CONTENT_GAP + TOOL_LABEL_SIZE * 0.5,
    );
    (icon, label)
}

/// 悬停时的柔和投影；`blur_width` 交给 epaint 栅格化，避免多层硬边矩形叠出灰圈。
fn paint_hover_shadow(painter: &egui::Painter, rect: egui::Rect, radius: u8, color: Color32) {
    if color.a() == 0 {
        return;
    }
    let mut shape = egui::epaint::RectShape::filled(
        rect.translate(egui::vec2(0.0, 3.0)).shrink(2.0),
        egui::CornerRadius::same(radius),
        color,
    );
    shape.blur_width = 7.0;
    painter.add(egui::Shape::Rect(shape));
}

/// 渐变填充按钮顶边的内高光（`inset 0 1px 0 rgba(255,255,255,.22)`）。
pub(super) fn paint_inset_top_highlight(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    color: Color32,
) {
    let inset = radius as f32 + 3.0;
    let y = (rect.top() + 1.0).round();
    paint_crisp_bar(
        painter,
        egui::Rect::from_min_size(
            egui::pos2(rect.left() + inset, y - 0.5),
            egui::vec2((rect.width() - 2.0 * inset).max(0.0), 1.0),
        ),
        color,
    );
}

pub(super) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// 把矩形四边对齐到物理像素边界，避免 1pt 边线横跨两个像素变成半透明的模糊灰线。
pub(super) fn snap_rect_to_pixels(rect: egui::Rect, ppp: f32) -> egui::Rect {
    let ppp = ppp.max(0.1);
    let s = |v: f32| (v * ppp).round() / ppp;
    egui::Rect::from_min_max(
        egui::pos2(s(rect.min.x), s(rect.min.y)),
        egui::pos2(s(rect.max.x), s(rect.max.y)),
    )
}

pub(super) fn snap_pos_to_pixels(p: egui::Pos2, ppp: f32) -> egui::Pos2 {
    let ppp = ppp.max(0.1);
    egui::pos2((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp)
}

/// 居中绘制文字并把字形排版盒左上角吸附到物理像素：`painter.text(CENTER_CENTER)`
/// 会按 `中心 - 半宽高` 算落点，字号/行高不是整数物理像素时字形会落在半像素上发虚；
/// 先量 galley 再对左上角取整，笔画与字体图集采样对齐，工具条标签更清晰。
fn paint_text_centered_crisp(
    painter: &egui::Painter,
    center: egui::Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let pos = center - galley.size() * 0.5;
    let pos = snap_pos_to_pixels(pos, painter.ctx().pixels_per_point());
    painter.galley(pos, galley, color);
}

/// 圆角矩形外轮廓采样点（屏幕顺时针，每个圆角 8 段，无重复顶点）。
pub(super) fn rounded_contour(rect: egui::Rect, radius: f32) -> Vec<egui::Pos2> {
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    if r <= 0.01 {
        return vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
    }
    const SEG: usize = 8;
    let corners = [
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
        ),
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            std::f32::consts::PI * 1.5,
        ),
        (egui::pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::PI * 0.5,
        ),
    ];
    let mut pts = Vec::with_capacity(4 * SEG);
    for (c, a0) in corners {
        for k in 0..SEG {
            let a = a0 + std::f32::consts::FRAC_PI_2 * k as f32 / SEG as f32;
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

/// 直接提交三角网格到 egui/WGPU 管线：Mesh 不经过 epaint 的 stroke/line 羽化，
/// 外轮廓只靠 WGPU 4x MSAA 抗锯齿，内部颜色纯净不发虚。
pub(super) fn submit_mesh(painter: &egui::Painter, mesh: egui::Mesh) {
    painter.add(egui::Shape::mesh(mesh));
}

/// 像素对齐的纯色圆角填充（替代带羽化边的 rect_filled，激活态/悬停态边缘更利落）。
pub(super) fn paint_crisp_rounded_fill(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    color: Color32,
) {
    if color.a() == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let rect = snap_rect_to_pixels(rect, painter.ctx().pixels_per_point());
    let pts = rounded_contour(rect, radius as f32);
    let mut mesh = egui::Mesh::default();
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(rect.center(), color));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    submit_mesh(painter, mesh);
}

/// 像素对齐的 1px 圆角环带边框（替代 `rect_stroke` 的双侧羽化描边）。
pub(super) fn paint_crisp_rounded_stroke(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    width: f32,
    color: Color32,
) {
    if color.a() == 0 || width <= 0.0 {
        return;
    }
    let rect = snap_rect_to_pixels(rect, painter.ctx().pixels_per_point());
    if rect.width() <= 2.0 * width || rect.height() <= 2.0 * width {
        return;
    }
    let outer = rounded_contour(rect, radius as f32);
    let inner = rounded_contour(rect.shrink(width), (radius as f32 - width).max(0.0));
    let n = outer.len() as u32;
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve((2 * n) as usize);
    for &p in outer.iter().chain(inner.iter()) {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (o0, o1, i0, i1) = (i, j, n + i, n + j);
        mesh.indices.extend_from_slice(&[o0, i0, o1, o1, i0, i1]);
    }
    submit_mesh(painter, mesh);
}

/// 像素对齐的纯色小直条（epaint 会把高度 ≤2px 的 rect_filled 转成羽化线段，细高光条必须走 Mesh）。
pub(super) fn paint_crisp_bar(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    if color.a() == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let rect = snap_rect_to_pixels(rect, painter.ctx().pixels_per_point());
    let mut mesh = egui::Mesh::default();
    for p in [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ] {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    mesh.indices = vec![0, 1, 2, 2, 1, 3];
    submit_mesh(painter, mesh);
}

/// 135° 对角圆角渐变：单个三角扇 Mesh + 平面线性顶点色，GPU 插值颜色，
/// 替代旧版「逐行 1px 条带」——旧条带会被 epaint 当羽化线段绘制，叠加出一道道横向模糊纹。
pub(super) fn paint_gradient_rounded(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    c0: Color32,
    c1: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let rect = snap_rect_to_pixels(rect, painter.ctx().pixels_per_point());
    let pts = rounded_contour(rect, radius as f32);
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let color_at = |p: egui::Pos2| {
        let u = (p.x - rect.left()) / w;
        let v = (p.y - rect.top()) / h;
        lerp_color(c0, c1, ((u + v) * 0.5).clamp(0.0, 1.0))
    };
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex::untextured(
        rect.center(),
        color_at(rect.center()),
    ));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color_at(p)));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    submit_mesh(painter, mesh);
}

/// 竖直方向的圆角渐变（参考页 `linear-gradient(180deg, top, bottom)`）。
pub(super) fn paint_vertical_gradient_rounded(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    top: Color32,
    bottom: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let rect = snap_rect_to_pixels(rect, painter.ctx().pixels_per_point());
    let pts = rounded_contour(rect, radius as f32);
    let h = rect.height().max(1.0);
    let color_at = |p: egui::Pos2| {
        let v = ((p.y - rect.top()) / h).clamp(0.0, 1.0);
        lerp_color(top, bottom, v)
    };
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex::untextured(
        rect.center(),
        color_at(rect.center()),
    ));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color_at(p)));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    submit_mesh(painter, mesh);
}

/// 下半区的功能盒子骨架：与参考页统一的「圆角 11 + 悬停上浮 2pt + 白底/描边/
/// 柔和投影」，图标 20pt、标签 11pt 居中；静止态保留一层透明同尺寸矩形，
/// 让布局测试仍能按 TOOLBOX_WIDTH × TOOLBOX_HEIGHT 找到功能盒。
fn toolbar_box_with_icon(
    ui: &mut egui::Ui,
    label: &str,
    hover: &str,
    paint_icon: impl FnOnce(&mut egui::Ui, egui::Rect, Color32),
) -> egui::Response {
    toolbar_box_with_icon_active(ui, label, hover, false, paint_icon)
}

/// 带持久激活态的功能盒子：光标/选区落在对应格式里时保持蓝紫渐变实底，
/// 与点击后的短时 `picked` 动画共用同一套视觉。
fn toolbar_box_with_icon_active(
    ui: &mut egui::Ui,
    label: &str,
    hover: &str,
    active: bool,
    paint_icon: impl FnOnce(&mut egui::Ui, egui::Rect, Color32),
) -> egui::Response {
    let pal = ToolbarPalette::for_ui(ui);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(TOOLBOX_WIDTH, TOOLBOX_HEIGHT),
        egui::Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let now = ui.input(|i| i.time);
        if resp.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(resp.id, now));
        }
        let picked_at: f64 = ui.ctx().data(|d| d.get_temp(resp.id)).unwrap_or(-10.0);
        let picked = active
            || (resp.is_pointer_button_down_on() || resp.clicked()) && !resp.double_clicked()
            || (now - picked_at) < 0.75;
        if (now - picked_at) < 0.75 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let hovered = resp.hovered();
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), hovered, 0.16);
        let ppp = ui.ctx().pixels_per_point();
        // 参考页 `.ai` 没有额外配色：AI助手与普通工具按钮共用同一套中性容器、
        // hover 白底/主题色以及 picked 蓝紫渐变交互。
        let radius = 10;
        let painter = ui.painter().clone();
        // 测试与布局探针按精确 TOOLBOX_WIDTH × TOOLBOX_HEIGHT 找底盒：保留一张透明底矩形。
        painter.rect_filled(rect, egui::CornerRadius::same(radius), Color32::TRANSPARENT);
        // 悬停整块上浮 2pt 后对齐物理像素，圆角与 1px 边线不落在半像素上。
        let draw_rect = snap_rect_to_pixels(rect.translate(egui::vec2(0.0, -2.0 * hover_t)), ppp);

        if picked {
            // 参考页 `.tool.picked` 蓝紫实底自带一层淡紫外投影，层次更清新。
            paint_hover_shadow(
                &painter,
                draw_rect,
                radius,
                Color32::from_rgba_unmultiplied(99, 102, 241, 68),
            );
            paint_gradient_rounded(&painter, draw_rect, radius, pal.primary, pal.primary2);
            paint_inset_top_highlight(
                &painter,
                draw_rect,
                radius,
                Color32::from_rgba_unmultiplied(255, 255, 255, 56),
            );
        } else if hover_t > 0.01 {
            // 普通按钮静止态透明（露出胶囊底色）；悬停时用不透明色平滑过渡到白底，
            // 避免半透明白叠在灰胶囊上显得发奶发灰。描边走像素对齐环带而非羽化 stroke。
            paint_hover_shadow(
                &painter,
                draw_rect,
                radius,
                pal.hover_shadow.gamma_multiply(hover_t),
            );
            let pill_bg = blend_over(pal.pill, pal.card);
            let bg = lerp_color(pill_bg, pal.hover_bg, hover_t);
            paint_crisp_rounded_fill(&painter, draw_rect, radius, bg);
            let ring = blend_over(pal.hover_ring.gamma_multiply(hover_t), bg);
            paint_crisp_rounded_stroke(&painter, draw_rect, radius, 1.0, ring);
        }

        let icon_color = if picked {
            Color32::WHITE
        } else {
            lerp_color(pal.tool_ink, pal.primary, hover_t)
        };
        let label_color = if picked {
            Color32::from_rgb(0xee, 0xf0, 0xff)
        } else {
            lerp_color(pal.tool_label, pal.primary, hover_t)
        };
        let (icon_center, label_center) = toolbar_content_centers(rect);
        let icon_center = snap_pos_to_pixels(icon_center - egui::vec2(0.0, 2.0 * hover_t), ppp);
        let label_center = label_center - egui::vec2(0.0, 2.0 * hover_t);
        let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(20.0, 20.0));
        paint_icon(ui, icon_rect, icon_color);
        paint_text_centered_crisp(
            ui.painter(),
            label_center,
            label,
            FontId::proportional(TOOL_LABEL_SIZE),
            label_color,
        );
    }
    super::toolbar_tip::attach(ui.ctx(), resp, rect.translate(egui::vec2(0.0, -2.0)), hover)
}

/// 带选中态的功能盒子：形状与 [`toolbar_box`] 完全一致，用于「视图」页的
/// 四个互斥视图按钮——当前模式用主题色渐变实底 + 白字标出。
pub(super) fn toolbar_toggle_box(
    ui: &mut egui::Ui,
    _theme: &crate::theme::Theme,
    icon: &str,
    label: &str,
    hover: &str,
    active: bool,
) -> egui::Response {
    let pal = ToolbarPalette::for_ui(ui);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(TOOLBOX_WIDTH, TOOLBOX_HEIGHT),
        egui::Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), hovered, 0.16);
        let ppp = ui.ctx().pixels_per_point();
        let radius = 10;
        let radius_c = egui::CornerRadius::same(radius);
        let painter = ui.painter().clone();
        painter.rect_filled(rect, radius_c, Color32::TRANSPARENT);
        let draw_rect = snap_rect_to_pixels(rect.translate(egui::vec2(0.0, -2.0 * hover_t)), ppp);
        if active {
            paint_hover_shadow(
                &painter,
                draw_rect,
                radius,
                Color32::from_rgba_unmultiplied(99, 102, 241, 68),
            );
            paint_gradient_rounded(&painter, draw_rect, radius, pal.primary, pal.primary2);
            paint_inset_top_highlight(
                &painter,
                draw_rect,
                radius,
                Color32::from_rgba_unmultiplied(255, 255, 255, 56),
            );
        } else if hover_t > 0.01 {
            paint_hover_shadow(
                &painter,
                draw_rect,
                radius,
                pal.hover_shadow.gamma_multiply(hover_t),
            );
            let pill_bg = blend_over(pal.pill, pal.card);
            let bg = lerp_color(pill_bg, pal.hover_bg, hover_t);
            paint_crisp_rounded_fill(&painter, draw_rect, radius, bg);
            let ring = blend_over(pal.hover_ring.gamma_multiply(hover_t), bg);
            paint_crisp_rounded_stroke(&painter, draw_rect, radius, 1.0, ring);
        }
        let icon_color = if active {
            Color32::WHITE
        } else {
            lerp_color(pal.tool_ink, pal.primary, hover_t)
        };
        let label_color = if active {
            Color32::from_rgb(0xee, 0xf0, 0xff)
        } else {
            lerp_color(pal.tool_label, pal.primary, hover_t)
        };
        let (icon_center, label_center) = toolbar_content_centers(rect);
        let icon_center = snap_pos_to_pixels(icon_center - egui::vec2(0.0, 2.0 * hover_t), ppp);
        let label_center = label_center - egui::vec2(0.0, 2.0 * hover_t);
        let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(20.0, 20.0));
        toolbar_icon(&painter, icon_rect, icon_color, icon);
        paint_text_centered_crisp(
            &painter,
            label_center,
            label,
            FontId::proportional(TOOL_LABEL_SIZE),
            label_color,
        );
    }
    let tip = if active {
        format!("{hover}（当前视图）")
    } else {
        hover.to_string()
    };
    super::toolbar_tip::attach(ui.ctx(), resp, rect.translate(egui::vec2(0.0, -2.0)), &tip)
}

/// 下半区的功能按钮：一个独立圆角盒子，上半放自绘图标、下半放文字。
pub(super) fn toolbar_box(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    hover: &str,
) -> egui::Response {
    toolbar_box_with_icon(ui, label, hover, |ui, icon_rect, fg| {
        toolbar_icon(ui.painter(), icon_rect, fg, icon);
    })
}

/// 与 [`toolbar_box`] 同样的按钮，但带持久激活态：用于开始/高级页的格式按钮，
/// 由当前光标或选区自动高亮，不依赖点击后的短时动画。
pub(super) fn toolbar_box_active(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    hover: &str,
    active: bool,
) -> egui::Response {
    toolbar_box_with_icon_active(ui, label, hover, active, |ui, icon_rect, fg| {
        toolbar_icon(ui.painter(), icon_rect, fg, icon);
    })
}

/// 与 [`toolbar_box`] 同样的按钮，但可带外部持久高亮（如 Emoji 弹窗打开期间
/// 对应按钮保持蓝紫实底，对齐参考页 `.tool.picked`），悬停提示不带「当前视图」后缀。
pub(super) fn toolbar_box_picked(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    hover: &str,
    picked: bool,
) -> egui::Response {
    toolbar_box_with_icon_active(ui, label, hover, picked, |ui, icon_rect, fg| {
        toolbar_icon(ui.painter(), icon_rect, fg, icon);
    })
}

/// 与 [`toolbar_box`] 同样的按钮，但图标使用编译期嵌入的 SVG（走 `IconCache` 单色 tint）。
pub(super) fn toolbar_box_svg(
    ui: &mut egui::Ui,
    icons: &mut crate::icons::IconCache,
    icon_key: &str,
    label: &str,
    hover: &str,
) -> egui::Response {
    toolbar_box_with_icon(ui, label, hover, |ui, icon_rect, fg| {
        icons.paint_ui(ui, icon_rect, icon_key, 20.0, fg);
    })
}

/// 功能组胶囊：把 n 个固定宽度的工具盒收进浅色圆角容器里
/// （对应参考页 `.grp`：pill 底色 + 细描边 + 顶部内高光）。
pub(super) fn toolbar_group_capsule(
    ui: &mut egui::Ui,
    pal: ToolbarPalette,
    box_top: f32,
    n: usize,
    inner_gap: f32,
    pad_x: f32,
) {
    let content_w = n as f32 * TOOLBOX_WIDTH + (n.saturating_sub(1)) as f32 * inner_gap;
    let pill_w = content_w + 2.0 * pad_x;
    let x = ui.cursor().min.x;
    let pill = egui::Rect::from_min_size(
        egui::pos2(x, box_top - super::TOOL_GROUP_PAD_Y),
        egui::vec2(pill_w, TOOLBOX_HEIGHT + 2.0 * super::TOOL_GROUP_PAD_Y),
    );
    let p = ui.painter().clone();
    let radius = egui::CornerRadius::same(super::TOOL_GROUP_RADIUS);
    // 胶囊底色改用像素对齐实心 Mesh 填充：epaint 的 rect_filled 会在圆角/边缘
    // 羽化出一圈半透明过渡，浅色胶囊看起来发灰发虚；透明 Rect 保留为布局/测试锚点。
    paint_crisp_rounded_fill(&p, pill, super::TOOL_GROUP_RADIUS, pal.pill);
    p.rect_filled(pill, radius, Color32::TRANSPARENT);
    paint_crisp_rounded_stroke(&p, pill, super::TOOL_GROUP_RADIUS, 1.0, pal.pill_border);
    let hy = (pill.top() + 1.0).round();
    paint_crisp_bar(
        &p,
        egui::Rect::from_min_size(
            egui::pos2(pill.left() + 14.0, hy - 0.5),
            egui::vec2((pill.width() - 28.0).max(0.0), 1.0),
        ),
        pal.pill_highlight,
    );
    ui.add_space(pad_x);
}

/// 下拉盒：上半 logo 图标，下半文字；小箭头固定在右上角（对齐参考页 `.caret`）。
pub(super) fn toolbar_dropdown_box(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    hover: &str,
) -> egui::Response {
    toolbar_dropdown_box_with_icon(ui, label, hover, |ui, icon_rect, fg| {
        toolbar_icon(ui.painter(), icon_rect, fg, icon);
    })
}

/// 下拉盒骨架：和普通功能盒同一套圆角、悬停、图标/标签网格与文字层级；
/// 仅多一枚右上角的小箭头，不再回退到 egui 默认按钮底色。
fn toolbar_dropdown_box_with_icon(
    ui: &mut egui::Ui,
    label: &str,
    hover: &str,
    paint_icon: impl FnOnce(&mut egui::Ui, egui::Rect, Color32),
) -> egui::Response {
    let pal = ToolbarPalette::for_ui(ui);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(TOOLBOX_WIDTH, TOOLBOX_HEIGHT),
        egui::Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.16);
        let radius = 10;
        let radius_c = egui::CornerRadius::same(radius);
        let painter = ui.painter().clone();
        let draw_rect = snap_rect_to_pixels(
            rect.translate(egui::vec2(0.0, -2.0 * hover_t)),
            ui.ctx().pixels_per_point(),
        );
        if hover_t > 0.01 {
            paint_hover_shadow(
                &painter,
                draw_rect,
                radius,
                pal.hover_shadow.gamma_multiply(hover_t),
            );
            let pill_bg = blend_over(pal.pill, pal.card);
            let bg = lerp_color(pill_bg, pal.hover_bg, hover_t);
            paint_crisp_rounded_fill(&painter, draw_rect, radius, bg);
            let ring = blend_over(pal.hover_ring.gamma_multiply(hover_t), bg);
            paint_crisp_rounded_stroke(&painter, draw_rect, radius, 1.0, ring);
        }
        painter.rect_filled(rect, radius_c, Color32::TRANSPARENT);

        let ppp = ui.ctx().pixels_per_point();
        let fg = lerp_color(pal.tool_ink, pal.primary, hover_t);
        let label_color = lerp_color(pal.tool_label, pal.primary, hover_t);
        let (icon_center, label_center) = toolbar_content_centers(rect);
        let icon_center = snap_pos_to_pixels(icon_center - egui::vec2(0.0, 2.0 * hover_t), ppp);
        let label_center = label_center - egui::vec2(0.0, 2.0 * hover_t);
        let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(20.0, 20.0));
        paint_icon(ui, icon_rect, fg);
        paint_text_centered_crisp(
            &painter,
            label_center,
            label,
            FontId::proportional(TOOL_LABEL_SIZE),
            label_color,
        );

        // 右上角小箭头：10pt 见方，距顶/右各 6pt；颜色固定用 muted（不随 hover 变）。
        let c = draw_rect.right_top() + egui::vec2(-11.0, 11.0);
        let stroke = egui::Stroke::new(1.3, pal.muted);
        ui.painter().line_segment(
            [c + egui::vec2(-3.2, -1.6), c + egui::vec2(0.0, 1.6)],
            stroke,
        );
        ui.painter().line_segment(
            [c + egui::vec2(0.0, 1.6), c + egui::vec2(3.2, -1.6)],
            stroke,
        );
    }
    super::toolbar_tip::attach(ui.ctx(), resp, rect.translate(egui::vec2(0.0, -2.0)), hover)
}

/// 下拉菜单的一行：左侧宽文字，右侧语义图标，hover 有浅底反馈。
/// 内容提示与其它下拉共用这一套行样式；Mermaid 下拉在新 crate 里按同一几何自绘。
pub(super) fn dropdown_menu_row(
    ui: &mut egui::Ui,
    label: &str,
    icon: &str,
    color: egui::Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(190.0, 30.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(4),
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        ui.painter().text(
            egui::pos2(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            ui.visuals().text_color(),
        );
        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 27.0, rect.center().y - 9.0),
            egui::vec2(18.0, 18.0),
        );
        toolbar_icon(ui.painter(), icon_rect, color, icon);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 菜单顶部 logo：圆角徽标 + 图标，配一行标题，和下面的选项区分开。
/// `icon` 决定徽标里的符号，`title` 决定右侧文字；两个下拉共用同一套几何。
pub(super) fn dropdown_menu_header(
    ui: &mut egui::Ui,
    theme: &crate::theme::Theme,
    icon: &str,
    title: &str,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(5),
            theme.accent.gamma_multiply(0.28),
        );
        toolbar_icon(
            ui.painter(),
            egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
            theme.accent,
            icon,
        );
        ui.label(
            egui::RichText::new(title)
                .size(12.5)
                .strong()
                .color(theme.text),
        );
    });
}

/// 按功能名画一个简洁的线性图标。只用 ASCII 字形和 painter 图元，
/// 不依赖 emoji / 扩展符号字体，避免不同平台上缺字变成豆腐块。
/// 工具条选项卡左侧的线条图标：按参考网页的 24×24 viewBox 坐标绘制，
/// 统一线宽并随颜色 / 缩放变化，比栅格 SVG 在任意 DPI 下都清晰。
/// `center` 是图标中心，`size` 是外接方框边长。
pub(super) fn paint_toolbar_tab_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    size: f32,
    fg: Color32,
    icon: &str,
) {
    let u = size / 24.0;
    let p = |x: f32, y: f32| center + egui::vec2((x - 12.0) * u, (y - 12.0) * u);
    let stroke = egui::Stroke::new((2.0 * u).max(1.45), fg);
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment(
            [p(a.0, a.1), p(b.0, b.1)],
            egui::Stroke::new((2.0 * u).max(1.45), fg),
        )
    };
    let poly = |pts: &[(f32, f32)], close: bool| {
        let mut v: Vec<egui::Pos2> = pts.iter().map(|&(x, y)| p(x, y)).collect();
        if close {
            v.push(v[0]);
        }
        painter.add(egui::Shape::line(v, stroke));
    };
    match icon {
        "tab_start" => {
            line((4.0, 6.0), (20.0, 6.0));
            line((4.0, 12.0), (20.0, 12.0));
            line((4.0, 18.0), (14.0, 18.0));
        }
        "tab_insert" => {
            line((12.0, 5.0), (12.0, 19.0));
            line((5.0, 12.0), (19.0, 12.0));
        }
        "tab_chart" => {
            poly(&[(3.0, 3.0), (3.0, 21.0), (21.0, 21.0)], false);
            poly(
                &[(7.0, 15.0), (11.0, 11.0), (14.0, 14.0), (19.0, 8.0)],
                false,
            );
        }
        "tab_advanced" => {
            poly(
                &[
                    (12.0, 3.0),
                    (14.5, 8.5),
                    (20.0, 11.0),
                    (14.5, 13.5),
                    (12.0, 19.0),
                    (9.5, 13.5),
                    (4.0, 11.0),
                    (9.5, 8.5),
                ],
                true,
            );
        }
        "tab_view" => {
            // 眼睛外轮廓：上下两条对称弧线 + 中间瞳孔圆。
            let mut top = Vec::with_capacity(19);
            let mut bottom = Vec::with_capacity(19);
            for i in 0..=18 {
                let t = i as f32 / 18.0;
                let x = 2.0 + 20.0 * t;
                let dy = 7.0 * (std::f32::consts::PI * t).sin();
                top.push(p(x, 12.0 - dy));
                bottom.push(p(x, 12.0 + dy));
            }
            painter.add(egui::Shape::line(top, stroke));
            painter.add(egui::Shape::line(bottom, stroke));
            painter.circle_stroke(p(12.0, 12.0), 3.0 * u, stroke);
        }
        "tab_tools" => {
            // 斜放的开口扳手：圆弧头 + 斜柄，缺口朝右上。
            let head = p(15.0, 9.0);
            let r = 3.7 * u;
            let mut arc = Vec::with_capacity(17);
            for i in 0..=16 {
                let deg = -15.0 + 300.0 * (i as f32 / 16.0);
                let a = deg.to_radians();
                arc.push(egui::pos2(head.x + r * a.cos(), head.y + r * a.sin()));
            }
            painter.add(egui::Shape::line(arc, stroke));
            line((12.5, 11.5), (5.0, 19.0));
        }
        "tab_ai" => {
            poly(
                &[
                    (12.0, 3.0),
                    (13.6, 7.4),
                    (18.0, 9.0),
                    (13.6, 10.6),
                    (12.0, 15.0),
                    (10.4, 10.6),
                    (6.0, 9.0),
                    (10.4, 7.4),
                ],
                true,
            );
        }
        _ => {}
    }
}

pub(super) fn toolbar_icon(painter: &egui::Painter, rect: egui::Rect, fg: Color32, icon: &str) {
    if super::toolbar_reference_icons::paint_reference_icon(painter, rect, fg, icon) {
        return;
    }
    let c = rect.center();
    let stroke = egui::Stroke::new(1.6, fg);
    // 参数化圆弧：egui 的 painter 没有公开 arc 图元，用折线近似
    // （与 painter_undo_redo 的圆弧同一做法）。角度用标准数学系，
    // y 轴向下，所以 PI..2π 画出的是屏幕上的上半圆。
    let arc = |painter: &egui::Painter,
               center: egui::Pos2,
               r: f32,
               a0: f32,
               a1: f32,
               stroke: egui::Stroke| {
        let steps = 14;
        let pts: Vec<egui::Pos2> = (0..=steps)
            .map(|i| {
                let t = a0 + (a1 - a0) * (i as f32 / steps as f32);
                egui::pos2(center.x + r * t.cos(), center.y + r * t.sin())
            })
            .collect();
        painter.add(egui::Shape::line(pts, stroke));
    };
    let text = |s: &str, size: f32, at: egui::Pos2| {
        // 参考页 `.tool .ic` 用 750 字重；正文静态字体没有可变轴，走真粗体字族。
        painter.text(
            at,
            Align2::CENTER_CENTER,
            s,
            FontId::new(size, egui::FontFamily::Name("markd-bold".into())),
            fg,
        );
    };
    match icon {
        "undo" => painter_undo_redo(painter, rect, Color32::TRANSPARENT, fg, false),
        "redo" => painter_undo_redo(painter, rect, Color32::TRANSPARENT, fg, true),
        // 折叠按钮的两态必须都是对称的 V / ∧：之前 down 态第二条线
        // 收在 (6, 3)，画成「斜线 + 水平尾巴」，看起来像折坏的箭头。
        "chevron_up" => {
            let apex = c + egui::vec2(0.0, -3.0);
            painter.line_segment(
                [c + egui::vec2(-5.5, 2.5), apex],
                egui::Stroke::new(1.6, fg),
            );
            painter.line_segment([apex, c + egui::vec2(5.5, 2.5)], egui::Stroke::new(1.6, fg));
        }
        "chevron_down" => {
            let apex = c + egui::vec2(0.0, 3.0);
            painter.line_segment(
                [c + egui::vec2(-5.5, -2.5), apex],
                egui::Stroke::new(1.6, fg),
            );
            painter.line_segment(
                [apex, c + egui::vec2(5.5, -2.5)],
                egui::Stroke::new(1.6, fg),
            );
        }
        "search" => painter_search_icon(painter, rect, Color32::TRANSPARENT, fg),
        "zoom_in" | "zoom_out" => {
            painter.circle_stroke(c + egui::vec2(-1.0, -1.0), 6.5, stroke);
            painter.line_segment([c + egui::vec2(3.6, 3.6), c + egui::vec2(9.5, 9.5)], stroke);
            painter.line_segment(
                [c + egui::vec2(-4.5, -1.0), c + egui::vec2(2.5, -1.0)],
                stroke,
            );
            if icon == "zoom_in" {
                painter.line_segment(
                    [c + egui::vec2(-1.0, -4.5), c + egui::vec2(-1.0, 2.5)],
                    stroke,
                );
            }
        }
        "fit" => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = c + egui::vec2(8.0 * dx, 7.0 * dy);
                painter.line_segment([corner, corner + egui::vec2(-4.5 * dx, 0.0)], stroke);
                painter.line_segment([corner, corner + egui::vec2(0.0, -4.5 * dy)], stroke);
            }
        }
        "paragraph" => text("P", 21.0, c),
        "h1" => text("H1", 18.0, c),
        "h2" => text("H2", 18.0, c),
        "h3" => text("H3", 18.0, c),
        "h4" => text("H4", 18.0, c),
        "h5" => text("H5", 18.0, c),
        "h6" => text("H6", 18.0, c),
        "bold" => text("B", 21.0, c),
        "underline" => {
            text("U", 20.0, c - egui::vec2(0.0, 2.0));
            painter.line_segment(
                [c + egui::vec2(-8.0, 9.0), c + egui::vec2(8.0, 9.0)],
                stroke,
            );
        }
        "italic" => text("I", 21.0, c),
        "strike" => {
            text("S", 21.0, c);
            painter.line_segment(
                [c + egui::vec2(-9.0, 0.0), c + egui::vec2(9.0, 0.0)],
                stroke,
            );
        }
        "highlight" => {
            // 荧光笔：笔尾 → 笔身 → 笔尖一笔画成一个多边形（分成两块画会留下
            // 一条抗锯齿接缝），下面一道粗横杠；新版参考页把它与整组统一为单色，
            // 不再固定橙黄，悬停时随 fg 一起变强调色、按下时变白。
            painter.add(egui::Shape::convex_polygon(
                vec![
                    c + egui::vec2(11.1, -8.4), // 笔尾右上
                    c + egui::vec2(6.9, -12.6), // 笔尾左上
                    c + egui::vec2(-1.1, -4.6), // 笔身与笔尖交界（上侧）
                    c + egui::vec2(-4.0, 2.5),  // 笔尖
                    c + egui::vec2(3.1, -0.4),  // 笔身与笔尖交界（下侧）
                ],
                fg,
                egui::Stroke::NONE,
            ));
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(c.x - 10.0, c.y + 5.8),
                    egui::pos2(c.x + 10.0, c.y + 10.8),
                ),
                egui::CornerRadius::same(2),
                fg,
            );
        }
        "font_color" => {
            // 字母 A 与整组统一为单色；只在下面保留 14×3 的红色色条作为语义提示。
            text("A", 20.0, c - egui::vec2(0.0, 1.0));
            painter.rect_filled(
                egui::Rect::from_center_size(egui::pos2(c.x, c.y + 11.5), egui::vec2(14.0, 3.0)),
                egui::CornerRadius::same(2),
                Color32::from_rgb(0xf4, 0x3f, 0x5e),
            );
        }
        "line_break" => {
            // 回车箭头 ⏎：上一行文字 → 折到下一行，只用线段画，不依赖符号字体。
            painter.line_segment(
                [c + egui::vec2(-9.0, -7.0), c + egui::vec2(7.0, -7.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(7.0, -7.0), c + egui::vec2(7.0, 3.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(7.0, 3.0), c + egui::vec2(-9.0, 3.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-5.0, -1.0), c + egui::vec2(-9.0, 3.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-9.0, 3.0), c + egui::vec2(-5.0, 7.0)],
                stroke,
            );
        }
        "topic" => {
            // 父子主题：上面的父级方框用折线连到下面的子级方框。
            let parent =
                egui::Rect::from_center_size(c + egui::vec2(-3.0, -5.0), egui::vec2(15.0, 9.0));
            let child =
                egui::Rect::from_center_size(c + egui::vec2(4.0, 6.0), egui::vec2(15.0, 9.0));
            painter.rect_stroke(parent, 2.0, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(child, 2.0, stroke, egui::StrokeKind::Inside);
            let start = egui::pos2(parent.center().x, parent.bottom());
            let mid = egui::pos2(parent.center().x, parent.bottom() + 3.5);
            let end = egui::pos2(child.left(), mid.y);
            painter.line_segment([start, mid], stroke);
            painter.line_segment([mid, end], stroke);
            painter.line_segment([end, egui::pos2(end.x, child.center().y)], stroke);
        }
        "list" => {
            for (i, len) in [10.0_f32, 13.0, 8.0].into_iter().enumerate() {
                let y = c.y - 9.0 + i as f32 * 9.0;
                painter.circle_filled(egui::pos2(c.x - 10.0, y), 1.6, fg);
                painter.line_segment(
                    [egui::pos2(c.x - 5.0, y), egui::pos2(c.x - 5.0 + len, y)],
                    stroke,
                );
            }
        }
        "ordered_list" => {
            for (i, n) in ["1.", "2.", "3."].into_iter().enumerate() {
                let y = c.y - 9.0 + i as f32 * 9.0;
                text(n, 9.0, egui::pos2(c.x - 11.0, y));
                painter.line_segment(
                    [egui::pos2(c.x - 3.0, y), egui::pos2(c.x + 11.0, y)],
                    stroke,
                );
            }
        }
        "task_list" => {
            for i in 0..3 {
                let y = c.y - 9.0 + i as f32 * 9.0;
                let box_rect =
                    egui::Rect::from_center_size(egui::pos2(c.x - 10.0, y), egui::vec2(8.0, 8.0));
                painter.rect_stroke(
                    box_rect,
                    egui::CornerRadius::same(1),
                    stroke,
                    egui::StrokeKind::Outside,
                );
                if i == 0 {
                    painter.line_segment(
                        [egui::pos2(c.x - 13.0, y), egui::pos2(c.x - 10.0, y + 2.5)],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(c.x - 10.0, y + 2.5),
                            egui::pos2(c.x - 6.0, y - 3.0),
                        ],
                        stroke,
                    );
                }
                painter.line_segment(
                    [egui::pos2(c.x - 3.0, y), egui::pos2(c.x + 11.0, y)],
                    stroke,
                );
            }
        }
        // 下面三个是下拉菜单行里用的小尺寸列表图标：大图标按 18pt 行高画会溢出，
        // 这里统一压到 ±7pt，和 callout / diagram 的线性风格一致。
        "list_compact" => {
            for i in 0..3 {
                let y = c.y - 5.0 + i as f32 * 5.0;
                painter.circle_filled(egui::pos2(c.x - 6.5, y), 1.1, fg);
                painter.line_segment([egui::pos2(c.x - 2.5, y), egui::pos2(c.x + 7.0, y)], stroke);
            }
        }
        "ordered_compact" => {
            for i in 0..3 {
                let y = c.y - 5.0 + i as f32 * 5.0;
                text(&format!("{}", i + 1), 7.5, egui::pos2(c.x - 6.0, y));
                painter.line_segment([egui::pos2(c.x - 1.5, y), egui::pos2(c.x + 7.0, y)], stroke);
            }
        }
        "task_compact" => {
            for i in 0..3 {
                let y = c.y - 5.0 + i as f32 * 5.0;
                let b =
                    egui::Rect::from_center_size(egui::pos2(c.x - 5.5, y), egui::vec2(5.0, 5.0));
                painter.rect_stroke(
                    b,
                    egui::CornerRadius::same(1),
                    stroke,
                    egui::StrokeKind::Outside,
                );
                if i == 0 {
                    painter.line_segment(
                        [egui::pos2(c.x - 7.0, y), egui::pos2(c.x - 5.5, y + 1.5)],
                        stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(c.x - 5.5, y + 1.5),
                            egui::pos2(c.x - 3.0, y - 1.5),
                        ],
                        stroke,
                    );
                }
                painter.line_segment([egui::pos2(c.x - 1.0, y), egui::pos2(c.x + 7.0, y)], stroke);
            }
        }
        "align" => {
            for (i, len) in [18.0_f32, 10.0, 15.0].into_iter().enumerate() {
                let y = c.y - 7.0 + i as f32 * 7.0;
                painter.line_segment(
                    [
                        egui::pos2(c.x - len / 2.0, y),
                        egui::pos2(c.x + len / 2.0, y),
                    ],
                    stroke,
                );
            }
        }
        "shape" => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(25.0, 17.0)),
                egui::CornerRadius::same(5),
                stroke,
                egui::StrokeKind::Outside,
            );
        }
        "fill" => {
            let r = egui::Rect::from_center_size(c, egui::vec2(24.0, 18.0));
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(r.left() + 2.0, r.center().y),
                    egui::pos2(r.right() - 2.0, r.bottom() - 2.0),
                ),
                egui::CornerRadius::same(3),
                fg,
            );
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(4),
                stroke,
                egui::StrokeKind::Outside,
            );
        }
        "palette" => {
            for (dx, dy) in [(-6.0, -3.0), (6.0, -3.0), (0.0, 5.0)] {
                painter.circle_stroke(c + egui::vec2(dx, dy), 5.2, stroke);
            }
        }
        "watermark" => text("WM", 12.0, c),
        "width" => {
            // 两个小方框由一条斜线相连，表示连线宽度。
            let a = egui::Rect::from_center_size(c + egui::vec2(-6.0, -4.0), egui::vec2(8.0, 8.0));
            let b = egui::Rect::from_center_size(c + egui::vec2(6.0, 4.0), egui::vec2(8.0, 8.0));
            painter.line_segment([a.center(), b.center()], egui::Stroke::new(1.5, fg));
            painter.rect_stroke(
                a,
                egui::CornerRadius::same(2),
                egui::Stroke::new(1.5, fg),
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                b,
                egui::CornerRadius::same(2),
                egui::Stroke::new(1.5, fg),
                egui::StrokeKind::Inside,
            );
        }
        // 外框：虚线圆角方框 + 中间一个实心小方块。
        "frame" => {
            let outer = egui::Rect::from_center_size(c, egui::vec2(23.0, 16.0));
            let dash = 3.0;
            let gap = 2.0;
            let edge = |a: egui::Pos2, b: egui::Pos2| {
                let len = (b - a).length();
                if len <= 0.0 {
                    return;
                }
                let dir = (b - a) / len;
                let mut t = 0.0;
                while t < len {
                    let end = (t + dash).min(len);
                    painter.line_segment([a + dir * t, a + dir * end], egui::Stroke::new(1.3, fg));
                    t = end + gap;
                }
            };
            edge(outer.left_top(), outer.right_top());
            edge(outer.right_top(), outer.right_bottom());
            edge(outer.right_bottom(), outer.left_bottom());
            edge(outer.left_bottom(), outer.left_top());
            painter.rect_filled(
                egui::Rect::from_center_size(c, egui::vec2(12.0, 8.0)),
                egui::CornerRadius::same(2),
                fg,
            );
        }
        "border" => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(22.0, 16.0)),
                egui::CornerRadius::same(2),
                egui::Stroke::new(2.0, fg),
                egui::StrokeKind::Outside,
            );
        }
        "connector" => {
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [
                    c + egui::vec2(-11.0, 5.0),
                    c + egui::vec2(-2.0, 5.0),
                    c + egui::vec2(2.0, -5.0),
                    c + egui::vec2(11.0, -5.0),
                ],
                false,
                egui::Color32::TRANSPARENT,
                egui::Stroke::new(1.8, fg),
            ));
        }
        // 展开：三行主题 + 向下箭头。
        "expand" => {
            for dy in [-6.0_f32, 0.0, 6.0] {
                painter.line_segment(
                    [c + egui::vec2(-9.0, dy), c + egui::vec2(1.0, dy)],
                    egui::Stroke::new(1.6, fg),
                );
            }
            painter.line_segment(
                [c + egui::vec2(7.0, -5.0), c + egui::vec2(7.0, 4.0)],
                egui::Stroke::new(1.6, fg),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    c + egui::vec2(7.0, 6.0),
                    c + egui::vec2(4.0, 3.0),
                    c + egui::vec2(10.0, 3.0),
                ],
                fg,
                egui::Stroke::NONE,
            ));
        }
        // 收起：左右两个向内箭头，表示折叠子树。
        "collapse" => {
            for dir in [-1.0_f32, 1.0] {
                let edge = c + egui::vec2(9.0 * dir, 0.0);
                painter.line_segment(
                    [edge, edge + egui::vec2(-4.0 * dir, 0.0)],
                    egui::Stroke::new(1.6, fg),
                );
                for dy in [-4.0_f32, 4.0] {
                    painter.line_segment(
                        [
                            edge + egui::vec2(0.0, dy),
                            edge + egui::vec2(-4.0 * dir, dy * 0.6),
                        ],
                        egui::Stroke::new(1.6, fg),
                    );
                }
            }
        }
        // 主题宽度：方框 + 左右双向箭头。
        "topic_width" => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(22.0, 14.0)),
                egui::CornerRadius::same(2),
                egui::Stroke::new(1.5, fg),
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [c + egui::vec2(-7.0, 0.0), c + egui::vec2(7.0, 0.0)],
                egui::Stroke::new(1.5, fg),
            );
            for dir in [-1.0_f32, 1.0] {
                let tip = c + egui::vec2(7.0 * dir, 0.0);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        tip,
                        tip + egui::vec2(-4.0 * dir, -3.0),
                        tip + egui::vec2(-4.0 * dir, 3.0),
                    ],
                    fg,
                    egui::Stroke::NONE,
                ));
            }
        }
        // 主题间距：左侧竖线 + 三条水平线，表示行距。
        "spacing" => {
            painter.line_segment(
                [c + egui::vec2(-9.0, -7.0), c + egui::vec2(-9.0, 7.0)],
                egui::Stroke::new(1.5, fg),
            );
            for dy in [-5.0_f32, 0.0, 5.0] {
                painter.line_segment(
                    [c + egui::vec2(-6.0, dy), c + egui::vec2(8.0, dy)],
                    egui::Stroke::new(1.5, fg),
                );
            }
        }
        // 边框类型：虚线方框。
        "border_type" => {
            let r = egui::Rect::from_center_size(c, egui::vec2(22.0, 17.0));
            let edge = |a: egui::Pos2, b: egui::Pos2| {
                let len = (b - a).length();
                if len <= 0.0 {
                    return;
                }
                let dir = (b - a) / len;
                let mut t = 0.0;
                while t < len {
                    let end = (t + 3.0).min(len);
                    painter.line_segment([a + dir * t, a + dir * end], egui::Stroke::new(1.5, fg));
                    t = end + 2.0;
                }
            };
            edge(r.left_top(), r.right_top());
            edge(r.right_top(), r.right_bottom());
            edge(r.right_bottom(), r.left_bottom());
            edge(r.left_bottom(), r.left_top());
        }
        // 边框颜色：方框描边 + 右下角色块。
        "border_color" => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c + egui::vec2(-2.0, -2.0), egui::vec2(20.0, 16.0)),
                egui::CornerRadius::same(3),
                egui::Stroke::new(1.6, fg),
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                egui::Rect::from_center_size(c + egui::vec2(8.0, 6.0), egui::vec2(9.0, 9.0)),
                egui::CornerRadius::same(2),
                fg,
            );
        }
        // 连线颜色：一条线段 + 右下角色块。
        "line_color" => {
            painter.line_segment(
                [c + egui::vec2(-11.0, -4.0), c + egui::vec2(3.0, -4.0)],
                egui::Stroke::new(1.6, fg),
            );
            painter.line_segment(
                [c + egui::vec2(3.0, -4.0), c + egui::vec2(9.0, 2.0)],
                egui::Stroke::new(1.6, fg),
            );
            painter.rect_filled(
                egui::Rect::from_center_size(c + egui::vec2(-4.0, 6.0), egui::vec2(10.0, 10.0)),
                egui::CornerRadius::same(2),
                fg,
            );
        }
        // 连线类型的四个预览图标：按当前选择动态画在按钮上。
        "connector_curve"
        | "connector_round_elbow"
        | "connector_sharp_elbow"
        | "connector_round_branch"
        | "connector_curve_branch"
        | "connector_line_branch" => {
            let kind = match icon {
                "connector_curve" => crate::render::MindConnector::Curve,
                "connector_round_elbow" => crate::render::MindConnector::RoundElbow,
                "connector_sharp_elbow" => crate::render::MindConnector::SharpElbow,
                "connector_round_branch" => crate::render::MindConnector::RoundBranch,
                "connector_curve_branch" => crate::render::MindConnector::CurveBranch,
                _ => crate::render::MindConnector::LineBranch,
            };
            crate::render::paint_connector_icon(
                painter,
                kind,
                egui::Rect::from_center_size(c, egui::vec2(rect.width().min(34.0), 14.0)),
                fg,
                1.6,
            );
        }
        "canvas" => {
            let r = egui::Rect::from_center_size(c, egui::vec2(25.0, 19.0));
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Outside,
            );
            for i in 1..3 {
                let x = r.left() + r.width() * i as f32 / 3.0;
                painter.line_segment(
                    [
                        egui::pos2(x, r.top() + 2.0),
                        egui::pos2(x, r.bottom() - 2.0),
                    ],
                    egui::Stroke::new(0.8, fg),
                );
            }
        }
        "ai" => text("AI", 15.0, c),
        "quote" => text("\"", 30.0, c),
        // 下拉按钮的 logo：圆角对话框 + 感叹号，对应「内容提示框」。
        "callout" => {
            let r = 10.0;
            let b = egui::Rect::from_center_size(c, egui::vec2(r * 2.0, r * 1.6));
            painter.rect_stroke(
                b,
                egui::CornerRadius::same(4),
                stroke,
                egui::StrokeKind::Outside,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 3.0, b.bottom()),
                    egui::pos2(c.x - 3.0, b.bottom() + 4.0),
                ],
                stroke,
            );
            painter.text(
                c + egui::vec2(0.0, -1.0),
                Align2::CENTER_CENTER,
                "!",
                FontId::proportional(14.0),
                fg,
            );
        }
        "note" => {
            // 蓝色信息圈：与正文里的提醒框图标同一形状，不依赖符号字体。
            painter.circle_stroke(c, 8.5, stroke);
            painter.circle_filled(egui::pos2(c.x, c.y - 3.6), 1.2, fg);
            painter.line_segment(
                [egui::pos2(c.x, c.y - 1.2), egui::pos2(c.x, c.y + 4.2)],
                stroke,
            );
        }
        "important" => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let radius = if i % 2 == 0 { 10.0 } else { 4.4 };
                pts.push(c + egui::vec2(angle.cos() * radius, angle.sin() * radius));
            }
            painter.add(egui::Shape::line(pts, stroke));
        }
        "caution" => {
            painter.add(egui::Shape::line(
                [
                    c + egui::vec2(0.0, -9.0),
                    c + egui::vec2(9.0, 7.0),
                    c + egui::vec2(-9.0, 7.0),
                    c + egui::vec2(0.0, -9.0),
                ]
                .to_vec(),
                stroke,
            ));
            painter.line_segment(
                [c + egui::vec2(0.0, -3.5), c + egui::vec2(0.0, 1.5)],
                stroke,
            );
            painter.circle_filled(c + egui::vec2(0.0, 4.6), 1.2, fg);
        }
        "warning" => {
            // 红色八角警示牌：与「注意」的三角形状区分开。
            let pts: Vec<egui::Pos2> = (0..8)
                .map(|i| {
                    let angle = std::f32::consts::PI / 8.0 + i as f32 * std::f32::consts::FRAC_PI_4;
                    c + egui::vec2(angle.cos() * 10.0, angle.sin() * 10.0)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [c + egui::vec2(0.0, -4.6), c + egui::vec2(0.0, 0.6)],
                stroke,
            );
            painter.circle_filled(c + egui::vec2(0.0, 4.6), 1.2, fg);
        }
        "tip" => {
            // 绿色灯泡：圆头 + 两条底座线 + 三根短光线。
            let bulb = egui::pos2(c.x, c.y - 2.5);
            painter.circle_stroke(bulb, 6.0, stroke);
            painter.line_segment(
                [
                    egui::pos2(c.x - 3.2, c.y + 4.0),
                    egui::pos2(c.x + 3.2, c.y + 4.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 2.0, c.y + 6.6),
                    egui::pos2(c.x + 2.0, c.y + 6.6),
                ],
                stroke,
            );
            for (dx, dy) in [(-1.0, -1.0), (0.0, -1.4), (1.0, -1.0)] {
                painter.line_segment(
                    [
                        bulb + egui::vec2(dx * 9.0, dy * 9.0),
                        bulb + egui::vec2(dx * 11.0, dy * 11.0),
                    ],
                    stroke,
                );
            }
        }
        "image" => {
            let r = egui::Rect::from_center_size(c, egui::vec2(24.0, 18.0));
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Outside,
            );
            painter.circle_filled(c + egui::vec2(-6.0, -4.0), 2.0, fg);
            painter.line_segment(
                [
                    r.left_bottom() + egui::vec2(2.0, -1.0),
                    r.right_bottom() - egui::vec2(2.0, 2.0),
                ],
                stroke,
            );
        }
        "link" => {
            let a = c + egui::vec2(-5.0, -4.0);
            let b = c + egui::vec2(5.0, 4.0);
            painter.rect_stroke(
                egui::Rect::from_center_size(a, egui::vec2(14.0, 8.0)),
                egui::CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Outside,
            );
            painter.rect_stroke(
                egui::Rect::from_center_size(b, egui::vec2(14.0, 8.0)),
                egui::CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Outside,
            );
        }
        "relation" => {
            // 关联：右上角小圆环引出一条 S 曲线，箭头落在左下。
            let ring = c + egui::vec2(6.0, -6.5);
            painter.circle_stroke(ring, 3.2, egui::Stroke::new(1.4, fg));
            let start = ring + egui::vec2(-2.0, 2.2);
            let end = c + egui::vec2(-8.5, 7.5);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [
                    start,
                    c + egui::vec2(5.0, 7.0),
                    c + egui::vec2(-3.0, 7.0),
                    end,
                ],
                false,
                Color32::TRANSPARENT,
                egui::Stroke::new(1.4, fg),
            ));
            painter.line_segment(
                [end, end + egui::vec2(1.0, -4.6)],
                egui::Stroke::new(1.4, fg),
            );
            painter.line_segment(
                [end, end + egui::vec2(4.6, -1.2)],
                egui::Stroke::new(1.4, fg),
            );
        }
        "anchor" => {
            // 锚：顶部圆环 + 竖杆 + 横担 + 底部圆弧钩爪。只用图元，不依赖符号字体。
            painter.circle_stroke(c + egui::vec2(0.0, -8.5), 2.6, stroke);
            painter.line_segment(
                [c + egui::vec2(0.0, -5.9), c + egui::vec2(0.0, 7.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-6.5, -3.2), c + egui::vec2(6.5, -3.2)],
                stroke,
            );
            // 底部钩爪：下半圆（屏幕坐标里 y 向下，0..π 画出的就是下凸的弧）。
            arc(
                painter,
                c + egui::vec2(0.0, 1.0),
                6.6,
                0.0,
                std::f32::consts::PI,
                stroke,
            );
        }
        "bookmark" => {
            // 书签线框：顶部横线 + 两侧竖线 + 底部 V 形缺口。
            let pts = vec![
                c + egui::vec2(-6.5, -9.0),
                c + egui::vec2(6.5, -9.0),
                c + egui::vec2(6.5, 9.0),
                c + egui::vec2(0.0, 4.0),
                c + egui::vec2(-6.5, 9.0),
                c + egui::vec2(-6.5, -9.0),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        "video" => {
            // 播放器外形：圆角屏幕 + 中间一个线性播放三角。
            let r = egui::Rect::from_center_size(c, egui::vec2(24.0, 17.0));
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Outside,
            );
            let tri = [
                egui::pos2(c.x - 2.5, c.y - 4.0),
                egui::pos2(c.x - 2.5, c.y + 4.0),
                egui::pos2(c.x + 4.5, c.y),
            ];
            painter.line_segment([tri[0], tri[1]], stroke);
            painter.line_segment([tri[1], tri[2]], stroke);
            painter.line_segment([tri[2], tri[0]], stroke);
        }
        "file" => {
            // 附件：一页纸 + 右上角折角，下面两道文字线，与其余线框图标同一语言。
            let r = egui::Rect::from_center_size(c + egui::vec2(0.0, 0.5), egui::vec2(16.0, 20.0));
            let fold = 5.5_f32;
            let a = egui::pos2(r.left(), r.top());
            let b = egui::pos2(r.right() - fold, r.top());
            let d = egui::pos2(r.right(), r.top() + fold);
            let e = r.right_bottom();
            let f = r.left_bottom();
            for (p, q) in [(a, b), (b, d), (d, e), (e, f), (f, a)] {
                painter.line_segment([p, q], stroke);
            }
            // 折角内侧两笔，让右上角看着是翻起来的而不是被切掉一块。
            let g = egui::pos2(r.right() - fold, r.top() + fold);
            painter.line_segment([b, g], stroke);
            painter.line_segment([g, d], stroke);
            for dy in [1.0_f32, 5.5] {
                let y = r.center().y + dy;
                painter.line_segment(
                    [
                        egui::pos2(r.left() + 3.0, y),
                        egui::pos2(r.right() - 3.0, y),
                    ],
                    egui::Stroke::new(1.3, fg),
                );
            }
        }
        "formula" => text("f(x)", 15.0, c),
        // 下拉菜单行里用的小号公式标记：18pt 行图标放不下 15pt 的 f(x)。
        "formula_compact" => text("f(x)", 11.5, c),
        "code" => text("</>", 14.0, c),
        "code_block" => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(18.0, 15.0)),
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            let l = c + egui::vec2(-3.6, 0.0);
            let r = c + egui::vec2(3.6, 0.0);
            painter.add(egui::Shape::line(
                vec![
                    l + egui::vec2(-2.0, -3.2),
                    l + egui::vec2(-5.0, 0.0),
                    l + egui::vec2(-2.0, 3.2),
                ],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![
                    r + egui::vec2(2.0, -3.2),
                    r + egui::vec2(5.0, 0.0),
                    r + egui::vec2(2.0, 3.2),
                ],
                stroke,
            ));
        }
        "code_group" => {
            let back =
                egui::Rect::from_center_size(c + egui::vec2(-2.5, -2.5), egui::vec2(14.0, 14.0));
            let front =
                egui::Rect::from_center_size(c + egui::vec2(2.5, 2.5), egui::vec2(14.0, 14.0));
            painter.rect_stroke(
                back,
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(front, egui::CornerRadius::same(2), Color32::TRANSPARENT);
            painter.rect_stroke(
                front,
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        "ai_spark" | "ai_continue" => {
            let s = rect.width().min(rect.height()) / 24.0;
            let pt = |x: f32, y: f32| c + egui::vec2((x - 12.0) * s, (y - 11.0) * s);
            let pts = vec![
                pt(12.0, 2.0),
                pt(14.4, 8.0),
                pt(21.0, 11.0),
                pt(14.4, 13.8),
                pt(12.0, 20.0),
                pt(9.6, 13.8),
                pt(3.0, 11.0),
                pt(9.6, 8.0),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        "ai_wand" => {
            let s = rect.width().min(rect.height()) / 24.0;
            let pt = |x: f32, y: f32| c + egui::vec2((x - 12.0) * s, (y - 12.0) * s);
            painter.add(egui::Shape::line(
                vec![pt(4.0, 20.0), pt(16.0, 8.0)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![pt(15.0, 4.0), pt(15.0, 2.0)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![pt(15.0, 16.0), pt(15.0, 14.0)],
                stroke,
            ));
            painter.add(egui::Shape::line(vec![pt(8.0, 9.0), pt(6.0, 9.0)], stroke));
            painter.add(egui::Shape::line(
                vec![pt(18.0, 9.0), pt(20.0, 9.0)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![pt(12.0, 3.0), pt(12.0, 5.0)],
                stroke,
            ));
        }
        "ai_globe" => {
            painter.circle_stroke(c, 9.0, stroke);
            painter.line_segment(
                [c + egui::vec2(-9.0, 0.0), c + egui::vec2(9.0, 0.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(0.0, -9.0), c + egui::vec2(0.0, 9.0)],
                stroke,
            );
            let rx = 4.2;
            let pts: Vec<_> = (0..=20)
                .map(|i| {
                    let t = i as f32 / 20.0 * std::f32::consts::TAU;
                    c + egui::vec2(rx * t.cos(), 9.0 * t.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
        }
        "ai_summary" => {
            for (y, w) in [(-5.0_f32, 16.0_f32), (0.0, 16.0), (5.0, 10.0)] {
                painter.line_segment(
                    [c + egui::vec2(-8.0, y), c + egui::vec2(-8.0 + w, y)],
                    stroke,
                );
            }
        }
        // ---- 视图选项卡：四个视图模式 + 全屏显示 ----
        // 源码视图：一页文档里放 </>，与「代码」按钮区分开（后者是纯符号）。
        "view_source" => {
            let page = egui::Rect::from_center_size(c, egui::vec2(21.0, 23.0));
            let fold = 5.0;
            let a = page.left_top();
            let b = egui::pos2(page.right() - fold, page.top());
            let d = egui::pos2(page.right(), page.top() + fold);
            let e = page.right_bottom();
            let f = page.left_bottom();
            let edges = egui::Stroke::new(1.4, fg);
            for (p, q) in [(a, b), (b, d), (d, e), (e, f), (f, a)] {
                painter.line_segment([p, q], edges);
            }
            let g = egui::pos2(page.right() - fold, page.top() + fold);
            painter.line_segment([b, g], edges);
            painter.line_segment([g, d], edges);
            text("</>", 9.5, c + egui::vec2(0.0, 3.0));
        }
        // 专注视图：四角取景框 + 中心聚焦圆点（像相机对焦在一点）。
        "view_focus" => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = c + egui::vec2(9.5 * dx, 8.5 * dy);
                painter.line_segment([corner, corner - egui::vec2(4.6 * dx, 0.0)], stroke);
                painter.line_segment([corner, corner - egui::vec2(0.0, 4.6 * dy)], stroke);
            }
            painter.circle_stroke(c, 4.2, stroke);
            painter.circle_filled(c, 1.5, fg);
        }
        // 打字机视图：上方一张纸（两道文字线）+ 下方机身与三个按键。
        "view_typewriter" => {
            let paper =
                egui::Rect::from_min_max(c + egui::vec2(-6.0, -10.0), c + egui::vec2(6.0, 0.5));
            painter.rect_stroke(
                paper,
                egui::CornerRadius::same(1),
                egui::Stroke::new(1.4, fg),
                egui::StrokeKind::Inside,
            );
            for dy in [-6.8_f32, -3.6] {
                painter.line_segment(
                    [c + egui::vec2(-3.4, dy), c + egui::vec2(3.4, dy)],
                    egui::Stroke::new(1.1, fg),
                );
            }
            let body =
                egui::Rect::from_min_max(c + egui::vec2(-9.0, 0.5), c + egui::vec2(9.0, 8.0));
            painter.rect_stroke(
                body,
                egui::CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Inside,
            );
            for dx in [-4.6_f32, 0.0, 4.6] {
                painter.circle_filled(c + egui::vec2(dx, 4.4), 1.1, fg);
            }
        }
        // 即时渲染视图：一只眼睛（实时预览 / 所见即所得），用两段二次曲线画眼睑。
        "view_render" => {
            let quad = |p0: egui::Pos2, p1: egui::Pos2, p2: egui::Pos2| -> Vec<egui::Pos2> {
                (0..=12)
                    .map(|i| {
                        let t = i as f32 / 12.0;
                        let u = 1.0 - t;
                        egui::pos2(
                            u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
                            u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
                        )
                    })
                    .collect()
            };
            let left = c + egui::vec2(-10.0, 0.0);
            let right = c + egui::vec2(10.0, 0.0);
            painter.add(egui::Shape::line(
                quad(left, c + egui::vec2(0.0, -8.0), right),
                stroke,
            ));
            painter.add(egui::Shape::line(
                quad(left, c + egui::vec2(0.0, 8.0), right),
                stroke,
            ));
            painter.circle_stroke(c, 3.4, stroke);
            painter.circle_filled(c, 1.4, fg);
        }
        // 全屏显示：四角向外张开的斜箭头（与「适应窗口」的角框区分开）。
        "fullscreen" => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let tail = c + egui::vec2(2.6 * dx, 2.6 * dy);
                let tip = c + egui::vec2(8.2 * dx, 7.2 * dy);
                painter.line_segment([tail, tip], egui::Stroke::new(1.7, fg));
                painter.line_segment(
                    [tip, tip - egui::vec2(4.0 * dx, 0.0)],
                    egui::Stroke::new(1.7, fg),
                );
                painter.line_segment(
                    [tip, tip - egui::vec2(0.0, 4.0 * dy)],
                    egui::Stroke::new(1.7, fg),
                );
            }
        }
        // 退出全屏（浮在右上角的小按钮里）：四角向内收的斜箭头。
        "fullscreen_exit" => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let tip = c + egui::vec2(2.4 * dx, 2.4 * dy);
                let tail = c + egui::vec2(7.2 * dx, 6.4 * dy);
                painter.line_segment([tail, tip], egui::Stroke::new(1.5, fg));
                painter.line_segment(
                    [tip, tip + egui::vec2(3.4 * dx, 0.0)],
                    egui::Stroke::new(1.5, fg),
                );
                painter.line_segment(
                    [tip, tip + egui::vec2(0.0, 3.4 * dy)],
                    egui::Stroke::new(1.5, fg),
                );
            }
        }
        "table" => {
            let r = egui::Rect::from_center_size(c, egui::vec2(24.0, 16.0));
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Outside,
            );
            painter.line_segment(
                [egui::pos2(c.x, r.top()), egui::pos2(c.x, r.bottom())],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(r.left(), c.y), egui::pos2(r.right(), c.y)],
                stroke,
            );
        }
        "rule" => {
            for (dy, len) in [(-5.0_f32, 8.0), (0.0, 12.0), (5.0, 8.0)] {
                painter.line_segment([c + egui::vec2(-len, dy), c + egui::vec2(len, dy)], stroke);
            }
        }
        "chart" => {
            painter.line_segment(
                [c + egui::vec2(-12.0, 9.0), c + egui::vec2(12.0, 9.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-12.0, 9.0), c + egui::vec2(-12.0, -9.0)],
                stroke,
            );
            for (i, h) in [7.0_f32, 12.0, 9.0].into_iter().enumerate() {
                let x = c.x - 7.0 + i as f32 * 7.0;
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x - 2.0, c.y + 8.0 - h),
                        egui::pos2(x + 2.0, c.y + 8.0),
                    ),
                    egui::CornerRadius::same(1),
                    fg,
                );
            }
        }
        "flowchart" => {
            let a = egui::Rect::from_center_size(c + egui::vec2(-9.0, -5.0), egui::vec2(10.0, 7.0));
            let b = egui::Rect::from_center_size(c + egui::vec2(9.0, 5.0), egui::vec2(10.0, 7.0));
            painter.rect_stroke(
                a,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Outside,
            );
            painter.rect_stroke(
                b,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Outside,
            );
            let mid = egui::pos2(c.x, a.center().y);
            painter.line_segment([egui::pos2(a.right(), mid.y), mid], stroke);
            painter.line_segment([mid, egui::pos2(mid.x, b.center().y)], stroke);
            painter.line_segment(
                [
                    egui::pos2(mid.x, b.center().y),
                    egui::pos2(b.left(), b.center().y),
                ],
                stroke,
            );
        }
        "footnote" => text("FN", 14.0, c),
        "toc" => text("TOC", 12.0, c),
        "upload" => {
            let top = c + egui::vec2(0.0, -9.0);
            let bottom = c + egui::vec2(0.0, 5.0);
            painter.line_segment([top, bottom], stroke);
            painter.line_segment([top, c + egui::vec2(-5.0, -4.0)], stroke);
            painter.line_segment([top, c + egui::vec2(5.0, -4.0)], stroke);
            painter.line_segment(
                [c + egui::vec2(-10.0, 9.0), c + egui::vec2(10.0, 9.0)],
                stroke,
            );
        }
        "html" => {
            // 尖括号对：一看就是「写标签」，和「代码」的 </> 区分开。
            text("<>", 16.0, c);
        }
        // 标注：便签方框 + 右下角斜铅笔。
        "annotation" => {
            let box_rect =
                egui::Rect::from_min_max(c + egui::vec2(-11.0, -9.0), c + egui::vec2(7.0, 5.0));
            painter.rect_stroke(box_rect, 3.0, stroke, egui::StrokeKind::Outside);
            for dy in [-4.0_f32, 0.0] {
                painter.line_segment([c + egui::vec2(-7.0, dy), c + egui::vec2(0.0, dy)], stroke);
            }
            // 铅笔：笔身 + 笔尖，斜放在便签右下角。
            painter.line_segment(
                [c + egui::vec2(0.0, 9.0), c + egui::vec2(9.0, 0.0)],
                egui::Stroke::new(2.2, fg),
            );
            painter.line_segment(
                [c + egui::vec2(0.0, 9.0), c + egui::vec2(-2.0, 10.0)],
                egui::Stroke::new(1.4, fg),
            );
        }
        "comment" => {
            // 对话气泡：圆角矩形 + 左下小尾巴 + 三点省略号，表示「附着一段说明」。
            let box_rect =
                egui::Rect::from_min_max(c + egui::vec2(-9.0, -7.0), c + egui::vec2(9.0, 5.0));
            painter.rect_stroke(box_rect, 4.0, stroke, egui::StrokeKind::Outside);
            painter.add(egui::Shape::line(
                vec![
                    c + egui::vec2(-5.0, 4.0),
                    c + egui::vec2(-7.0, 9.0),
                    c + egui::vec2(-1.0, 4.0),
                ],
                stroke,
            ));
            for dx in [-4.0_f32, 0.0, 4.0] {
                painter.circle_filled(c + egui::vec2(dx, -1.0), 1.2, fg);
            }
        }
        // 小尺寸图表标记：菜单徽标与右侧行图标共用，和 callout 的线性风格一致。
        "diagram" => {
            painter.line_segment(
                [c + egui::vec2(-7.0, 5.5), c + egui::vec2(7.0, 5.5)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-7.0, 5.5), c + egui::vec2(-7.0, -6.0)],
                stroke,
            );
            for (i, h) in [3.5_f32, 6.5, 5.0].into_iter().enumerate() {
                let x = c.x - 4.5 + i as f32 * 5.0;
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x - 1.4, c.y + 5.0 - h),
                        egui::pos2(x + 1.4, c.y + 5.0),
                    ),
                    egui::CornerRadius::same(1),
                    fg,
                );
            }
            painter.add(egui::Shape::line(
                vec![
                    c + egui::vec2(-4.5, 0.0),
                    c + egui::vec2(0.5, -2.5),
                    c + egui::vec2(5.5, -5.0),
                ],
                stroke,
            ));
        }
        // Git 图：Remix Icon 官方 git-merge-line 的描边等价实现。
        "git_graph" => paint_git_merge_icon(painter, rect, fg),
        // 思维导图：左侧根节点 + 右侧两层分支，工具条小尺寸下也能一眼认出。
        "mindmap" => {
            let root = c + egui::vec2(-6.5, 0.0);
            painter.circle_filled(root, 3.0, fg);
            let branch_a = c + egui::vec2(2.0, -5.0);
            let branch_b = c + egui::vec2(2.0, 5.0);
            painter.line_segment([root + egui::vec2(3.0, 0.0), branch_a], stroke);
            painter.line_segment([root + egui::vec2(3.0, 0.0), branch_b], stroke);
            for (p, h) in [(branch_a, 2.5_f32), (branch_b, 2.5)] {
                painter.rect_filled(
                    egui::Rect::from_center_size(p, egui::vec2(6.0, h * 2.0)),
                    egui::CornerRadius::same(1),
                    fg,
                );
            }
            painter.line_segment(
                [branch_a + egui::vec2(3.0, 0.0), c + egui::vec2(7.5, -5.0)],
                stroke,
            );
            painter.line_segment(
                [branch_b + egui::vec2(3.0, 0.0), c + egui::vec2(7.5, 5.0)],
                stroke,
            );
        }
        "pdf" => text("PDF", 12.0, c),
        "pandoc" => {
            // 一页纸 + 向下箭头：与 upload 的向上箭头对称，表示「导出成文件」。
            painter.rect_stroke(
                egui::Rect::from_center_size(c + egui::vec2(0.0, -4.0), egui::vec2(14.0, 12.0)),
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Outside,
            );
            let top = c + egui::vec2(0.0, 0.0);
            let bottom = c + egui::vec2(0.0, 10.0);
            painter.line_segment([top, bottom], stroke);
            painter.line_segment([bottom, c + egui::vec2(-4.0, 6.0)], stroke);
            painter.line_segment([bottom, c + egui::vec2(4.0, 6.0)], stroke);
        }
        // 两个占位比对按钮的图标：只做视觉区分，不绑定任何业务。
        "doc_diff" => {
            for dx in [-5.0, 5.0] {
                painter.rect_stroke(
                    egui::Rect::from_center_size(c + egui::vec2(dx, 0.0), egui::vec2(10.0, 14.0)),
                    egui::CornerRadius::same(1),
                    stroke,
                    egui::StrokeKind::Outside,
                );
            }
            painter.line_segment(
                [c + egui::vec2(0.0, -7.0), c + egui::vec2(0.0, 7.0)],
                stroke,
            );
        }
        "en_diff" => text("Aa", 15.0, c),
        // 语言转换占位按钮：只做视觉区分，暂不绑定业务。
        "zh_convert" => text("简繁", 11.0, c),
        "zh_en" => text("中英", 11.0, c),
        // 出版排版 / A4 打印视图占位按钮。
        "pub_typeset" => text("排版", 11.0, c),
        "pub_print" => text("A4", 12.0, c),
        // 文档加密占位按钮。
        "doc_encrypt" => text("加密", 11.0, c),
        // 沙箱代码（云端执行）占位按钮。
        "sandbox" => text("沙箱", 11.0, c),
        // 时光机占位按钮。
        "time_machine" => text("时光", 11.0, c),
        "snapshot" => {
            painter.circle_stroke(c, 11.0, stroke);
            painter.line_segment([c, c + egui::vec2(0.0, -7.0)], stroke);
            painter.line_segment([c, c + egui::vec2(5.0, 3.0)], stroke);
        }
        "graph" => {
            let p = [
                c + egui::vec2(-10.0, 6.0),
                c + egui::vec2(9.0, -7.0),
                c + egui::vec2(10.0, 8.0),
            ];
            painter.line_segment([p[0], p[1]], stroke);
            painter.line_segment([p[0], p[2]], stroke);
            for q in p {
                painter.circle_filled(q, 3.2, fg);
            }
        }
        "stats" => {
            for (i, h) in [10.0_f32, 17.0, 13.0].into_iter().enumerate() {
                let x = c.x - 10.0 + i as f32 * 10.0;
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x - 3.0, c.y + 9.0 - h),
                        egui::pos2(x + 3.0, c.y + 9.0),
                    ),
                    egui::CornerRadius::same(1),
                    fg,
                );
            }
        }
        // 主界面侧栏导航的六个图标。这些行框比工具条盒子小（约 18pt），
        // 所以尺寸全部按 rect 高度比例取，不写死偏移。
        // 工作台：2×2 田字格。
        "dashboard" => {
            let s = rect.height() * 0.34;
            let gap = rect.height() * 0.12;
            let origin = c - egui::vec2(s + gap / 2.0, s + gap / 2.0);
            for dx in [0.0, s + gap] {
                for dy in [0.0, s + gap] {
                    painter.rect_stroke(
                        egui::Rect::from_min_size(origin + egui::vec2(dx, dy), egui::vec2(s, s)),
                        egui::CornerRadius::same(1),
                        egui::Stroke::new(1.3, fg),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        // 团队空间：一前一后两个人（后位的头和肩都小一号、偏右上）。
        "team" => {
            let h = rect.height();
            let head_r = h * 0.16;
            let draw_person =
                |painter: &egui::Painter, head_c: egui::Pos2, head_r: f32, stroke: egui::Stroke| {
                    painter.circle_stroke(head_c, head_r, stroke);
                    let shoulder_r = head_r * 2.1;
                    let sc = egui::pos2(head_c.x, head_c.y + head_r + shoulder_r * 0.9);
                    let arc = |a0: f32, a1: f32| {
                        let steps = 12;
                        let pts: Vec<egui::Pos2> = (0..=steps)
                            .map(|i| {
                                let t = a0 + (a1 - a0) * (i as f32 / steps as f32);
                                egui::pos2(sc.x + shoulder_r * t.cos(), sc.y + shoulder_r * t.sin())
                            })
                            .collect();
                        painter.add(egui::Shape::line(pts, stroke));
                    };
                    arc(std::f32::consts::PI, 2.0 * std::f32::consts::PI);
                };
            draw_person(
                painter,
                c + egui::vec2(h * 0.16, -h * 0.18),
                head_r * 0.8,
                egui::Stroke::new(1.3, fg),
            );
            draw_person(painter, c + egui::vec2(-h * 0.1, 0.0), head_r, stroke);
        }
        // 消息抽屉标题栏的置顶图钉。
        "pin" => {
            let h = rect.height();
            painter.circle_stroke(c + egui::vec2(h * 0.12, -h * 0.12), h * 0.17, stroke);
            painter.line_segment(
                [
                    c + egui::vec2(h * 0.02, -h * 0.02),
                    c + egui::vec2(-h * 0.24, h * 0.26),
                ],
                stroke,
            );
        }
        // 工具条「图片上云」等仍需要的线性云朵（主界面导航的云文件改用嵌入 SVG）。
        "cloud" => {
            let h = rect.height();
            let base_y = c.y + h * 0.20;
            let r_big = h * 0.26;
            let r_small = h * 0.16;
            let left = c.x - (r_small + r_big);
            let small_cx = left + r_small;
            let big_cx = small_cx + r_small + r_big;
            let pi = std::f32::consts::PI;
            arc(
                painter,
                egui::pos2(small_cx, base_y),
                r_small,
                pi,
                2.0 * pi,
                stroke,
            );
            arc(
                painter,
                egui::pos2(big_cx, base_y),
                r_big,
                pi,
                2.0 * pi,
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(small_cx - r_small, base_y),
                    egui::pos2(big_cx + r_big, base_y),
                ],
                stroke,
            );
        }
        // 主界面顶栏右侧常见功能图标。
        "bell" => {
            let h = rect.height();
            let w = h * 0.28;
            arc(
                painter,
                c + egui::vec2(0.0, -h * 0.02),
                w,
                std::f32::consts::PI,
                2.0 * std::f32::consts::PI,
                stroke,
            );
            let bottom_y = c.y + h * 0.22;
            painter.line_segment(
                [
                    c + egui::vec2(-w, -h * 0.02),
                    c + egui::vec2(-w * 1.25, bottom_y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    c + egui::vec2(w, -h * 0.02),
                    c + egui::vec2(w * 1.25, bottom_y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    c + egui::vec2(-w * 1.25, bottom_y),
                    c + egui::vec2(w * 1.25, bottom_y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    c + egui::vec2(0.0, -h * 0.30),
                    c + egui::vec2(0.0, -h * 0.38),
                ],
                stroke,
            );
            painter.circle_filled(c + egui::vec2(0.0, bottom_y + h * 0.11), h * 0.07, fg);
        }
        "panel_right" => {
            let h = rect.height();
            let r = egui::Rect::from_center_size(c, egui::vec2(h * 0.72, h * 0.60));
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            let x = c.x + h * 0.13;
            painter.line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], stroke);
        }
        "headset" => {
            let h = rect.height();
            let r = h * 0.26;
            arc(
                painter,
                c + egui::vec2(0.0, h * 0.02),
                r,
                std::f32::consts::PI,
                2.0 * std::f32::consts::PI,
                stroke,
            );
            let pad_top = c.y - h * 0.02;
            let pad_bottom = c.y + h * 0.20;
            painter.line_segment(
                [
                    egui::pos2(c.x - r, pad_top),
                    egui::pos2(c.x - r, pad_bottom),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + r, pad_top),
                    egui::pos2(c.x + r, pad_bottom),
                ],
                stroke,
            );
            let mic_y = c.y + h * 0.32;
            painter.line_segment(
                [egui::pos2(c.x + r, pad_bottom), egui::pos2(c.x + r, mic_y)],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + r, mic_y),
                    egui::pos2(c.x + h * 0.06, mic_y),
                ],
                stroke,
            );
        }
        "sliders" => {
            let h = rect.height();
            let w = h * 0.74;
            for (i, dy) in [-h * 0.20, 0.0, h * 0.20].into_iter().enumerate() {
                let y = c.y + dy;
                painter.line_segment(
                    [egui::pos2(c.x - w / 2.0, y), egui::pos2(c.x + w / 2.0, y)],
                    stroke,
                );
                let kx = match i {
                    0 => c.x - w * 0.18,
                    1 => c.x + w * 0.20,
                    _ => c.x - w * 0.05,
                };
                painter.circle_filled(egui::pos2(kx, y), h * 0.075, fg);
            }
        }
        "badge" => {
            let h = rect.height();
            let r = h * 0.38;
            let pts: Vec<egui::Pos2> = (0..6)
                .map(|i| {
                    let t = std::f32::consts::FRAC_PI_6 + i as f32 * std::f32::consts::TAU / 6.0;
                    c + egui::vec2(r * t.cos(), r * t.sin())
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(pts, fg, egui::Stroke::NONE));
            let white = egui::Stroke::new(1.4, egui::Color32::WHITE);
            painter.line_segment(
                [
                    c + egui::vec2(-h * 0.14, 0.0),
                    c + egui::vec2(-h * 0.03, h * 0.12),
                ],
                white,
            );
            painter.line_segment(
                [
                    c + egui::vec2(-h * 0.03, h * 0.12),
                    c + egui::vec2(h * 0.16, -h * 0.12),
                ],
                white,
            );
        }
        // 主界面侧栏新增导航图标。
        "clock" => {
            let r = rect.height() * 0.34;
            painter.circle_stroke(c, r, stroke);
            painter.line_segment([c, c + egui::vec2(0.0, -r * 0.56)], stroke);
            painter.line_segment([c, c + egui::vec2(r * 0.42, r * 0.26)], stroke);
        }
        "star" => {
            let r_out = rect.height() * 0.40;
            let r_in = r_out * 0.45;
            let mut pts = Vec::with_capacity(11);
            for i in 0..10 {
                let t = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { r_out } else { r_in };
                pts.push(c + egui::vec2(r * t.cos(), r * t.sin()));
            }
            pts.push(pts[0]);
            painter.add(egui::Shape::line(pts, stroke));
        }
        "share" => {
            let h = rect.height();
            let r = h * 0.11;
            let a = c + egui::vec2(-h * 0.26, -h * 0.22);
            let b = c + egui::vec2(-h * 0.26, h * 0.22);
            let d = c + egui::vec2(h * 0.28, 0.0);
            painter.line_segment([a, d], stroke);
            painter.line_segment([b, d], stroke);
            for p in [a, b, d] {
                painter.circle_stroke(p, r, stroke);
            }
        }
        "folder" => {
            let h = rect.height();
            let w = h * 0.78;
            let left = c.x - w / 2.0;
            let right = c.x + w / 2.0;
            let top = c.y - h * 0.27;
            let bottom = c.y + h * 0.28;
            let pts = vec![
                egui::pos2(left, bottom),
                egui::pos2(left, top + h * 0.12),
                egui::pos2(left + w * 0.28, top + h * 0.12),
                egui::pos2(left + w * 0.40, top),
                egui::pos2(right, top),
                egui::pos2(right, bottom),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        "bulb" => {
            let h = rect.height();
            painter.circle_stroke(c + egui::vec2(0.0, -h * 0.10), h * 0.24, stroke);
            for dy in [h * 0.20, h * 0.29] {
                painter.line_segment(
                    [c + egui::vec2(-h * 0.11, dy), c + egui::vec2(h * 0.11, dy)],
                    stroke,
                );
            }
        }
        "device" => {
            let h = rect.height();
            painter.rect_stroke(
                egui::Rect::from_center_size(
                    c + egui::vec2(0.0, -h * 0.08),
                    egui::vec2(h * 0.62, h * 0.44),
                ),
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Outside,
            );
            painter.line_segment(
                [c + egui::vec2(0.0, h * 0.14), c + egui::vec2(0.0, h * 0.27)],
                stroke,
            );
            painter.line_segment(
                [
                    c + egui::vec2(-h * 0.2, h * 0.27),
                    c + egui::vec2(h * 0.2, h * 0.27),
                ],
                stroke,
            );
        }
        "tag" => {
            let h = rect.height();
            let pts = vec![
                c + egui::vec2(-h * 0.34, -h * 0.26),
                c + egui::vec2(h * 0.04, -h * 0.26),
                c + egui::vec2(h * 0.38, 0.0),
                c + egui::vec2(h * 0.04, h * 0.26),
                c + egui::vec2(-h * 0.34, h * 0.26),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.circle_filled(c + egui::vec2(-h * 0.16, 0.0), h * 0.055, fg);
        }
        // 摘要：一个「}」大括号，和画布上的摘要气泡保持同一形状。
        "summary" => {
            let x = c.x - 2.0;
            let half = 10.0;
            let w = 5.0;
            let k = 4.5;
            let tip = x + w * 1.5;
            for pts in [
                [
                    egui::pos2(x, c.y - half),
                    egui::pos2(x + w, c.y - half),
                    egui::pos2(x + w, c.y - k),
                    egui::pos2(tip, c.y),
                ],
                [
                    egui::pos2(tip, c.y),
                    egui::pos2(x + w, c.y + k),
                    egui::pos2(x + w, c.y + half),
                    egui::pos2(x, c.y + half),
                ],
            ] {
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    pts,
                    false,
                    egui::Color32::TRANSPARENT,
                    egui::Stroke::new(1.7, fg),
                ));
            }
        }
        // 回收站：桶盖一条线 + 提手 + 桶身 + 两道竖纹。
        "trash" => {
            let h = rect.height();
            let w = h * 0.62;
            let top = c.y - h * 0.3;
            let bottom = c.y + h * 0.38;
            painter.line_segment(
                [
                    egui::pos2(c.x - w * 0.6, top),
                    egui::pos2(c.x + w * 0.6, top),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - w * 0.22, top),
                    egui::pos2(c.x - w * 0.22, top - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + w * 0.22, top),
                    egui::pos2(c.x + w * 0.22, top - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + w * 0.22, top - 3.0),
                    egui::pos2(c.x - w * 0.22, top - 3.0),
                ],
                stroke,
            );
            let body = egui::Rect::from_min_max(
                egui::pos2(c.x - w / 2.0, top + 3.0),
                egui::pos2(c.x + w / 2.0, bottom),
            );
            painter.rect_stroke(
                body,
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Outside,
            );
            for dx in [-w * 0.22, w * 0.22] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dx, body.top() + 4.0),
                        egui::pos2(c.x + dx, body.bottom() - 4.0),
                    ],
                    egui::Stroke::new(1.3, fg),
                );
            }
        }
        // 个人中心：单个人（头 + 肩）。
        "person" => {
            let h = rect.height();
            let head_r = h * 0.19;
            let head_c = c + egui::vec2(0.0, -h * 0.14);
            painter.circle_stroke(head_c, head_r, stroke);
            // 肩膀圆拱的顶点恰好落在头的下缘，看起来才是「头长在身体上」。
            let shoulder_r = head_r * 1.9;
            let sc = egui::pos2(c.x, head_c.y + head_r + shoulder_r);
            arc(
                painter,
                sc,
                shoulder_r,
                std::f32::consts::PI,
                2.0 * std::f32::consts::PI,
                stroke,
            );
        }
        // 选项：齿轮——中心圆 + 八根齿辐 + 同心内圆。
        "gear" => {
            let r_in = rect.height() * 0.24;
            let r_out = rect.height() * 0.42;
            painter.circle_stroke(c, r_in, stroke);
            painter.circle_filled(c, 1.4, fg);
            for i in 0..8 {
                let t = std::f32::consts::TAU * (i as f32 / 8.0);
                let dir = egui::vec2(t.cos(), t.sin());
                painter.line_segment(
                    [c + dir * r_in, c + dir * r_out],
                    egui::Stroke::new(1.6, fg),
                );
            }
        }
        // 文档缩略图：左侧正文页 + 右侧窄条概览 + 当前视口块。
        "minimap" => {
            let page = egui::Rect::from_center_size(c + egui::vec2(-3.0, 0.0), egui::vec2(12.0, 18.0));
            painter.rect_stroke(
                page,
                egui::CornerRadius::same(2),
                egui::Stroke::new(1.4, fg),
                egui::StrokeKind::Inside,
            );
            for dy in [-5.0_f32, -1.5, 2.0] {
                painter.line_segment(
                    [
                        egui::pos2(page.left() + 2.4, c.y + dy),
                        egui::pos2(page.right() - 3.0, c.y + dy),
                    ],
                    egui::Stroke::new(1.2, fg),
                );
            }
            let strip = egui::Rect::from_center_size(c + egui::vec2(9.0, 0.0), egui::vec2(5.0, 16.0));
            painter.rect_filled(
                strip,
                egui::CornerRadius::same(1),
                Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 64),
            );
            let vp = egui::Rect::from_center_size(c + egui::vec2(9.0, -2.5), egui::vec2(5.0, 6.0));
            painter.rect_filled(vp, egui::CornerRadius::same(1), fg);
        }
        "statusbar" => {
            // 窗口轮廓 + 底部高亮状态条：表示底部状态栏的显示/隐藏。
            let win = egui::Rect::from_center_size(c + egui::vec2(0.0, -1.0), egui::vec2(20.0, 15.0));
            painter.rect_stroke(
                win,
                egui::CornerRadius::same(2),
                egui::Stroke::new(1.4, fg),
                egui::StrokeKind::Inside,
            );
            let bar = egui::Rect::from_min_size(
                egui::pos2(win.left() + 2.2, win.bottom() - 4.4),
                egui::vec2(win.width() - 4.4, 2.4),
            );
            painter.rect_filled(bar, egui::CornerRadius::same(1), fg);
            for dx in [-6.0_f32, 0.0, 6.0] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dx, win.top() + 5.0),
                        egui::pos2(c.x + dx, win.top() + 7.0),
                    ],
                    egui::Stroke::new(1.1, fg),
                );
            }
        }
        // 滚动同步：左右两页 + 中间双向联动箭头，表示分屏两侧滚动位置同步。
        "scroll_sync" => {
            let page_w = 7.4;
            let page_h = 14.0;
            for dx in [-5.6_f32, 5.6] {
                let page = egui::Rect::from_center_size(c + egui::vec2(dx, 0.0), egui::vec2(page_w, page_h));
                painter.rect_stroke(
                    page,
                    egui::CornerRadius::same(1),
                    egui::Stroke::new(1.3, fg),
                    egui::StrokeKind::Inside,
                );
            }
            let y = c.y;
            painter.line_segment(
                [egui::pos2(c.x - 2.0, y), egui::pos2(c.x + 2.0, y)],
                egui::Stroke::new(1.4, fg),
            );
            for dir in [-1.0_f32, 1.0] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dir * 2.0, y),
                        egui::pos2(c.x + dir * 0.5, y - 2.0),
                    ],
                    egui::Stroke::new(1.4, fg),
                );
                painter.line_segment(
                    [
                        egui::pos2(c.x + dir * 2.0, y),
                        egui::pos2(c.x + dir * 0.5, y + 2.0),
                    ],
                    egui::Stroke::new(1.4, fg),
                );
            }
        }
        _ => text("?", 20.0, c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 六个主界面侧栏图标都能画出可见图元（不会出现空白或 panic）。
    #[test]
    fn sidebar_icons_draw_visible_shapes() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(18.0, 18.0));
        let mut out = ctx.run_ui(egui::RawInput::default(), |root| {
            let painter = egui::Painter::new(root.ctx().clone(), root.layer_id(), rect);
            for icon in [
                "dashboard",
                "team",
                "trash",
                "person",
                "gear",
                "clock",
                "star",
                "share",
                "folder",
                "bulb",
                "device",
                "tag",
                "bell",
                "panel_right",
                "headset",
                "sliders",
                "badge",
            ] {
                toolbar_icon(&painter, rect, egui::Color32::WHITE, icon);
            }
        });
        assert!(out.shapes.len() > 20, "侧栏自绘图标应画出足够多的图元");
        out.textures_delta.clear();
    }
}

/// `fg` 叠在不透明 `bg` 上；`Color32` 通道是预乘 alpha，因此这里直接做
/// `fg + bg * (1 - a)`，不再把 `fg.rgb()` 乘一次 alpha（否则半透明色会被压暗）。
fn blend_over(fg: Color32, bg: Color32) -> Color32 {
    let inv = 1.0 - fg.a() as f32 / 255.0;
    let mix = |x: u8, y: u8| (x as f32 + y as f32 * inv).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(
        mix(fg.r(), bg.r()),
        mix(fg.g(), bg.g()),
        mix(fg.b(), bg.b()),
    )
}

/// 状态栏专用的小尺寸模式图标：全部按标准 24×24 图标网格设计再映射到 `rect`，
/// 不会像直接复用工具栏大图标那样在小槽位里溢出或粗细不一。
pub(super) fn paint_status_mode_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: &str,
    fg: Color32,
) {
    let s = rect.width().min(rect.height()) / 24.0;
    let c = rect.center();
    // 以图标中心为原点、24×24 网格坐标 (-12..=12) 换算像素位置。
    let pt = |x: f32, y: f32| -> egui::Pos2 { c + egui::vec2(x * s, y * s) };
    let stroke_w = (1.85 * s).max(1.15);
    let stroke = egui::Stroke::new(stroke_w, fg);
    match icon {
        // 源码：干净的 </> 括号与斜杠（不叠外框和小字，避免小尺寸糊成一团）。
        "view_source" => {
            painter.add(egui::Shape::line(
                vec![pt(-3.5, -6.5), pt(-9.0, 0.0), pt(-3.5, 6.5)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![pt(3.5, -6.5), pt(9.0, 0.0), pt(3.5, 6.5)],
                stroke,
            ));
            painter.line_segment([pt(1.8, -7.5), pt(-1.8, 7.5)], stroke);
        }
        // 专注：取景器四角 L 框 + 中心细圆环，重心居中、线条克制。
        "view_focus" => {
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = pt(8.5 * sx, 8.5 * sy);
                painter.line_segment([corner, pt(3.8 * sx, 8.5 * sy)], stroke);
                painter.line_segment([corner, pt(8.5 * sx, 3.8 * sy)], stroke);
            }
            painter.circle_stroke(c, 3.4 * s, stroke);
        }
        // 打字机：等比缩小纸页 + 机身圆角矩形 + 三颗键帽与空格杆，比例严格内收在 15px 内。
        "view_typewriter" => {
            let thin = egui::Stroke::new((stroke_w * 0.72).max(0.85), fg);
            let paper = egui::Rect::from_min_max(pt(-5.5, -9.5), pt(5.5, -1.5));
            painter.rect_stroke(
                paper,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([pt(-3.0, -7.2), pt(3.0, -7.2)], thin);
            painter.line_segment([pt(-3.0, -4.6), pt(1.6, -4.6)], thin);
            let body = egui::Rect::from_min_max(pt(-9.5, -1.5), pt(9.5, 8.5));
            painter.rect_stroke(
                body,
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            for dx in [-4.4, 0.0, 4.4] {
                painter.circle_filled(pt(dx, 2.5), (1.15 * s).max(0.7), fg);
            }
            painter.line_segment([pt(-2.8, 5.6), pt(2.8, 5.6)], thin);
        }
        _ => toolbar_icon(painter, rect, fg, icon),
    }
}

/// 画一枚真正的矢量月牙：外圆主弧 + 内圆凹弧拼成的四边形条带网格。
/// 不依赖「叠一个背景色圆擦除」的假镂空，放在灰色轨道或悬停底色上都不会露白团。
fn paint_status_moon(painter: &egui::Painter, c: egui::Pos2, r1: f32, color: Color32) {
    const TAU: f32 = std::f32::consts::TAU;
    let d_vec = egui::vec2(r1 * 0.44, -r1 * 0.34);
    let d = d_vec.length();
    let r2 = r1 * 0.86;
    let phi = d_vec.y.atan2(d_vec.x);
    let cos_t = ((r1 * r1 - r2 * r2 + d * d) / (2.0 * r1 * d)).clamp(-1.0, 1.0);
    let t = cos_t.acos();
    // 外圆弧：从交点 A 绕背光侧到交点 B（逆时针经过 phi + PI）。
    let a_start = phi + t;
    let a_end = phi - t + TAU;
    let c2 = c + d_vec;
    let p_a = c + egui::vec2(a_start.cos(), a_start.sin()) * r1;
    let p_b = c + egui::vec2((phi - t).cos(), (phi - t).sin()) * r1;
    // 内圆弧从 P_A 到 P_B，必须途经朝向 C1 的方向 (C1 - C2)，这样才是凹向切口的月牙内缘。
    let b_a = (p_a - c2).y.atan2((p_a - c2).x);
    let b_b = (p_b - c2).y.atan2((p_b - c2).x);
    let mid_ang = (-d_vec).y.atan2(-d_vec.x);
    let ccw = (b_b - b_a).rem_euclid(TAU);
    let m_off = (mid_ang - b_a).rem_euclid(TAU);
    let sweep = if m_off <= ccw { ccw } else { ccw - TAU };

    const N: usize = 36;
    let mut outer = Vec::with_capacity(N + 1);
    let mut inner = Vec::with_capacity(N + 1);
    for i in 0..=N {
        let u = i as f32 / N as f32;
        let ao = a_start + (a_end - a_start) * u;
        outer.push(c + egui::vec2(ao.cos(), ao.sin()) * r1);
        let bi = b_a + sweep * u;
        inner.push(c2 + egui::vec2(bi.cos(), bi.sin()) * r2);
    }
    let mut mesh = egui::epaint::Mesh::default();
    for i in 0..N {
        let (o0, o1) = (outer[i], outer[i + 1]);
        let (n0, n1) = (inner[i], inner[i + 1]);
        let base = mesh.vertices.len() as u32;
        for p in [o0, o1, n1, n0] {
            mesh.colored_vertex(p, color);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(egui::Shape::Mesh(mesh.into()));
}

/// 状态栏的主题切换按钮（紧跟「打字机」+ 竖分隔线之后）：幽灵按钮风格。
/// 平时透明底、石板灰图标与文字，悬停铺浅色圆角底并转主题强调色；
/// 浅色时显示月牙 +「深色模式」，深色时显示太阳 +「浅色模式」。
pub(super) fn theme_switch_button(ui: &mut egui::Ui, theme: &Theme) -> egui::Response {
    let pal = ToolbarPalette::for_ui(ui);
    let dark = theme.kind.is_dark();
    let label = if dark { "浅色模式" } else { "深色模式" };
    let font = FontId::proportional(12.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.tool_label)
        .size()
        .x;
    let pad_x = 8.0;
    let gap = 6.0;
    let icon_w = 15.0;
    let h = 24.0;
    let w = pad_x * 2.0 + icon_w + gap + text_w;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let radius = egui::CornerRadius::same(6);
        let painter = ui.painter();
        if hovered {
            painter.rect_filled(rect, radius, pal.hover_bg);
        }
        let fg = if hovered {
            theme.accent
        } else {
            pal.tool_label
        };
        let c = egui::pos2(rect.left() + pad_x + icon_w * 0.5, rect.center().y);
        if dark {
            // 太阳：中心圆环 + 八条等距射线。
            painter.circle_stroke(c, 3.5, egui::Stroke::new(1.3, fg));
            for i in 0..8 {
                let ang = std::f32::consts::TAU * i as f32 / 8.0;
                let d = egui::vec2(ang.cos(), ang.sin());
                painter.line_segment([c + d * 5.3, c + d * 6.8], egui::Stroke::new(1.3, fg));
            }
        } else {
            paint_status_moon(painter, c, 6.2, fg);
        }
        painter.text(
            egui::pos2(rect.left() + pad_x + icon_w + gap, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if dark {
            "切换到浅色主题"
        } else {
            "切换到深色主题"
        })
}
