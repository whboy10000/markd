//! Author: aurelianus <aurelianus@126.com>

//! 侧边栏：文件树与大纲面板。

use crate::document::OutlineItem;
use crate::theme::Theme;
use crate::workspace::FileNode;
use egui::{self, RichText, Sense};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum SideAction {
    Open(PathBuf),
    ToggleDir(PathBuf),
    Jump(usize),
    /// 右键某行：请求显示上下文菜单（同时把侧栏切回文件列表页签）。
    Context(PathBuf),
    /// 右键大纲面板 / 标题行：请求显示「展开 / 折叠 / AI 辅助」菜单；
    /// `Some(block)` 表示右键落在某个标题行上（AI 可针对该小节续写 / 润色）。
    OutlineContext(Option<usize>),
}

pub fn file_tree(
    ui: &mut egui::Ui,
    nodes: &mut [FileNode],
    current: Option<&Path>,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    actions: &mut Vec<SideAction>,
) {
    fn walk(
        ui: &mut egui::Ui,
        nodes: &mut [FileNode],
        current: Option<&Path>,
        theme: &Theme,
        icons: &mut crate::icons::IconCache,
        actions: &mut Vec<SideAction>,
        depth: usize,
    ) {
        let full_w = ui.available_width();
        for n in nodes.iter_mut() {
            let selected = current.map(|c| c == n.path.as_path()).unwrap_or(false);
            if n.is_dir {
                let row = ui
                    .horizontal(|ui| {
                        ui.set_min_width(full_w.max(60.0));
                        ui.add_space(depth as f32 * 14.0);
                        // 展开箭头：自绘三角形，固定占一条与图标同高的窄带，
                        // 保证箭头始终垂直居中于图标（文字箭头基线不稳、且偏小）。
                        let (arrow_rect, _) = ui.allocate_exact_size(
                            egui::vec2(12.0, crate::icons::SIZE),
                            Sense::hover(),
                        );
                        let c = arrow_rect.center();
                        let (dx, dy) = (5.0, 4.0);
                        let pts: Vec<egui::Pos2> = if n.expanded {
                            // 向下：上边两个角，下尖一个角
                            vec![
                                egui::pos2(c.x - dx, c.y - dy),
                                egui::pos2(c.x + dx, c.y - dy),
                                egui::pos2(c.x, c.y + dy),
                            ]
                        } else {
                            // 向右：左边两个角，右尖一个角
                            vec![
                                egui::pos2(c.x - dy, c.y - dx),
                                egui::pos2(c.x - dy, c.y + dx),
                                egui::pos2(c.x + dy, c.y),
                            ]
                        };
                        ui.painter().add(egui::Shape::convex_polygon(
                            pts,
                            theme.dim,
                            egui::Stroke::NONE,
                        ));
                        let icon = crate::icons::folder_icon(&n.name, n.expanded);
                        icons.show(ui, &icon, crate::icons::SIZE);
                        ui.add(
                            egui::Label::new(RichText::new(&n.name).color(theme.text).strong())
                                .selectable(false),
                        );
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::Default);
                if row.clicked() {
                    actions.push(SideAction::ToggleDir(n.path.clone()));
                }
                if row.secondary_clicked() {
                    actions.push(SideAction::Context(n.path.clone()));
                }
                if n.expanded {
                    walk(
                        ui,
                        &mut n.children,
                        current,
                        theme,
                        icons,
                        actions,
                        depth + 1,
                    );
                }
            } else {
                let icon = crate::icons::file_icon(&n.name);
                let row = ui
                    .horizontal(|ui| {
                        ui.set_min_width(full_w.max(60.0));
                        ui.add_space(depth as f32 * 14.0 + 14.0);
                        icons.show(ui, icon, crate::icons::SIZE);
                        let mut r = RichText::new(&n.name);
                        if selected {
                            r = r.strong().color(theme.accent);
                        } else {
                            r = r.color(theme.text);
                        }
                        ui.add(egui::Label::new(r).selectable(false));
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::Default);
                if row.clicked() {
                    actions.push(SideAction::Open(n.path.clone()));
                }
                if row.secondary_clicked() {
                    actions.push(SideAction::Context(n.path.clone()));
                }
            }
        }
    }
    walk(ui, nodes, current, theme, icons, actions, 0);
}

/// 计算大纲每个条目的可见性：被折叠标题的所有下级条目（level 更大的连续段）隐藏。
#[cfg(test)]
fn outline_visibility(outline: &[OutlineItem], folded: &HashSet<usize>) -> Vec<bool> {
    let mut vis = Vec::with_capacity(outline.len());
    let mut hidden_under: Option<u8> = None;
    for (i, item) in outline.iter().enumerate() {
        if let Some(lv) = hidden_under {
            if item.level > lv {
                vis.push(false);
                continue;
            }
            hidden_under = None;
        }
        vis.push(true);
        if folded.contains(&i) {
            hidden_under = Some(item.level);
        }
    }
    vis
}

/// 大纲里所有「含下级标题」的父条目下标（与参考页 `outlineParent` 键集合一致）。
pub fn foldable_outline_items(outline: &[OutlineItem]) -> Vec<usize> {
    outline
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            outline
                .get(i + 1)
                .is_some_and(|n| n.level > item.level)
                .then_some(i)
        })
        .collect()
}

/// 参考页 `isAllOutlineCollapsed`：存在父标题且所有父标题都在 `folded` 集合里。
pub fn all_outline_collapsed(outline: &[OutlineItem], folded: &HashSet<usize>) -> bool {
    let parents = foldable_outline_items(outline);
    !parents.is_empty() && parents.iter().all(|i| folded.contains(i))
}

/// CSS `cubic-bezier(.22, 1, .36, 1)`（参考页大纲子树折叠/旋转缓动）。
fn outline_ease(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (x1, y1, x2, y2) = (0.22_f64, 1.0_f64, 0.36_f64, 1.0_f64);
    let cx =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * x1 + 3.0 * (1.0 - t) * t.powi(2) * x2 + t * t * t;
    let cy =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * y1 + 3.0 * (1.0 - t) * t.powi(2) * y2 + t * t * t;
    let mut t = x as f64;
    for _ in 0..6 {
        let err = cx(t) - x as f64;
        if err.abs() < 1e-6 {
            return cy(t) as f32;
        }
        let dt = 1e-6;
        let deriv = (cx((t + dt).min(1.0)) - cx((t - dt).max(0.0))) / (2.0 * dt);
        if deriv.abs() < 1e-6 {
            break;
        }
        t = (t - err / deriv).clamp(0.0, 1.0);
    }
    cy(t) as f32
}

/// 参考页大纲子树按 `.ol-children` 高度 0→1 展开进度计算每个条目的祖先可见度倍率与位置。
/// 返回 `(每行高度倍率 0..=1, 每行累计顶边 y)`，供非等高虚拟化列表与纯逻辑测试共用。
fn outline_row_progress(
    outline: &[OutlineItem],
    fold_anim: &dyn Fn(usize) -> f32,
    heights: &[f32],
) -> (Vec<f32>, Vec<f32>) {
    let mut mult = vec![1.0_f32; outline.len()];
    let mut tops = vec![0.0_f32; outline.len()];
    let mut stack: Vec<(u8, f32)> = Vec::new(); // (level, 子树剩余开合倍率 1 - fold_t)
    let mut y = 0.0_f32;
    for (i, item) in outline.iter().enumerate() {
        while stack.last().is_some_and(|s| s.0 >= item.level) {
            stack.pop();
        }
        let anc_open = stack.last().map(|s| s.1).unwrap_or(1.0);
        mult[i] = anc_open.clamp(0.0, 1.0);
        tops[i] = y;
        y += heights.get(i).copied().unwrap_or(OUTLINE_ROW_PITCH) * mult[i];
        let own_open = if outline.get(i + 1).is_some_and(|n| n.level > item.level) {
            1.0 - fold_anim(i)
        } else {
            1.0
        };
        stack.push((item.level, anc_open * own_open));
    }
    (mult, tops)
}

/// 大纲滚动条跟随主题：默认 egui 滚动条会取近似纯黑的控件前景色（拖动时更黑），
/// 在浅色主题里像一根突兀的黑条。这里与主界面侧栏用同一套口径：轨道用卡片底色，
/// 滑块按 `theme.dim` 的透明度分静止 / 悬停 / 拖动三档，拖动时也只是柔和的灰色。
fn apply_outline_scroll_style(ui: &mut egui::Ui, pal: &OutlinePalette) {
    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = pal.bg;
    visuals.widgets.inactive.fg_stroke.color = pal.line_strong;
    visuals.widgets.hovered.fg_stroke.color = pal.line_strong;
    visuals.widgets.active.fg_stroke.color = pal.line_strong;
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = true;
    scroll.floating_width = 6.0;
    scroll.bar_width = 10.0;
    scroll.floating_allocated_width = 0.0;
}

/// 大纲面板视图状态：控制滚动跟随高亮（只操作大纲树节点折叠，绝不收起侧栏本身）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OutlinePanelState {
    /// 正文滚动跟随当前命中的标题块下标（None 时只画普通态）。
    pub active_block: Option<usize>,
}

/// 大纲拖拽重排的一次落点：把 `from_block` 标题所属整节移向 `to_block` 标题之前/之后。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutlineMove {
    pub from_block: usize,
    pub to_block: usize,
    /// true = 放到目标章节整节之后；false = 放到目标标题之前。
    pub after: bool,
}

/// 大纲面板一帧的输出。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutlinePanelOut {
    /// 点击头部「折叠全部子标题 / 展开全部大纲」图标：Some(true) 折叠全部子标题，Some(false) 展开全部。
    pub toggle_all: Option<bool>,
    /// 松手完成的章节拖拽重排请求；由应用层真正搬动文档块。
    pub move_section: Option<OutlineMove>,
}

/// 参考网页 `.outline` 的配色映射：布局与色阶严格对齐，色相取当前编辑器主题。
pub struct OutlinePalette {
    pub dark: bool,
    /// 侧栏底色：与主编辑区同步（`theme.bg`；浅色 #FFFFFF、深色 #1E1E1E）。
    pub bg: egui::Color32,
    pub line: egui::Color32,
    pub line_strong: egui::Color32,
    pub card_bg: egui::Color32,
    /// 列表悬停胶囊底色（`--pill`）。
    pub pill: egui::Color32,
    /// 选中卡片底色（`--hover-bg`）：浅色为纯白卡片，深色为比底色略亮的浮层。
    pub hover_bg: egui::Color32,
    pub pill_line: egui::Color32,
    pub primary: egui::Color32,
    pub primary2: egui::Color32,
    pub glow: egui::Color32,
    pub ink: egui::Color32,
    pub ink_soft: egui::Color32,
    pub muted: egui::Color32,
}

impl OutlinePalette {
    /// 主色与强调色沿用参考页的紫色系（浅色 #6366f1→#8b5cf6，深色 #8b93ff→#a78bfa），
    /// 不跟随 VS Code 蓝色 accent；侧栏底色直接取 `theme.bg`，与主编辑区保持同步。
    pub fn from_theme(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let rgba = egui::Color32::from_rgba_unmultiplied;
        if dark {
            Self {
                dark,
                bg: theme.bg,
                line: rgba(255, 255, 255, 18),
                line_strong: rgba(255, 255, 255, 33),
                card_bg: egui::Color32::from_rgb(22, 28, 47),
                pill: rgba(255, 255, 255, 15),
                hover_bg: egui::Color32::from_rgb(35, 43, 70),
                pill_line: rgba(255, 255, 255, 26),
                primary: egui::Color32::from_rgb(139, 147, 255),
                primary2: egui::Color32::from_rgb(167, 139, 250),
                glow: rgba(139, 147, 255, 71),
                ink: egui::Color32::from_rgb(231, 235, 245),
                ink_soft: egui::Color32::from_rgb(170, 180, 204),
                muted: egui::Color32::from_rgb(107, 119, 150),
            }
        } else {
            Self {
                dark,
                bg: theme.bg,
                line: rgba(20, 30, 60, 18),
                line_strong: rgba(20, 30, 60, 31),
                card_bg: egui::Color32::WHITE,
                pill: egui::Color32::from_rgb(239, 242, 249),
                hover_bg: egui::Color32::WHITE,
                pill_line: rgba(20, 30, 60, 23),
                primary: egui::Color32::from_rgb(99, 102, 241),
                primary2: egui::Color32::from_rgb(139, 92, 246),
                glow: rgba(99, 102, 241, 46),
                ink: egui::Color32::from_rgb(27, 34, 51),
                ink_soft: egui::Color32::from_rgb(90, 100, 120),
                muted: egui::Color32::from_rgb(154, 163, 184),
            }
        }
    }
}
/// 侧栏面板背景色（供 `Panel::left` 的 Frame 与面板内部背景保持一致，避免色差）：
/// 与主编辑区 `theme.bg` 完全同步（浅色 #FFFFFF、深色 #1E1E1E）。
pub fn outline_bg_color(theme: &Theme) -> egui::Color32 {
    theme.bg
}

/// 侧栏外框描边色：参考页 `--line`（淡紫灰透明线）。
pub fn outline_border_color(theme: &Theme) -> egui::Color32 {
    OutlinePalette::from_theme(theme).line
}

fn mix_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    mix_color(a, b, t)
}

/// 预乘 alpha 衰减（RGB 与 A 同步缩放，用于淡入淡出叠加）。
fn fade_color(c: egui::Color32, factor: f32) -> egui::Color32 {
    c.gamma_multiply(factor.clamp(0.0, 1.0))
}

fn outline_font(size: f32, bold: bool, has_bold_family: bool) -> egui::FontId {
    if bold && has_bold_family {
        egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
    } else {
        egui::FontId::proportional(size)
    }
}

fn rounded_pts(rect: egui::Rect, radius: f32) -> Vec<egui::Pos2> {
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

fn snap_px(rect: egui::Rect, ppp: f32) -> egui::Rect {
    if ppp <= 0.0 {
        return rect;
    }
    egui::Rect::from_min_max(
        egui::pos2(
            (rect.min.x * ppp).round() / ppp,
            (rect.min.y * ppp).round() / ppp,
        ),
        egui::pos2(
            (rect.max.x * ppp).round() / ppp,
            (rect.max.y * ppp).round() / ppp,
        ),
    )
}

fn paint_crisp_fill(painter: &egui::Painter, rect: egui::Rect, radius: f32, color: egui::Color32) {
    if color.a() == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let ppp = painter.ctx().pixels_per_point();
    let rect = snap_px(rect, ppp);
    let pts = rounded_pts(rect, radius);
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
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_crisp_stroke(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    width: f32,
    color: egui::Color32,
) {
    if color.a() == 0 || width <= 0.0 {
        return;
    }
    let ppp = painter.ctx().pixels_per_point();
    let rect = snap_px(rect, ppp);
    if rect.width() <= 2.0 * width || rect.height() <= 2.0 * width {
        return;
    }
    let outer = rounded_pts(rect, radius);
    let inner = rounded_pts(rect.shrink(width), (radius - width).max(0.0));
    let n = outer.len() as u32;
    let mut mesh = egui::Mesh::default();
    for &p in outer.iter().chain(inner.iter()) {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.indices
            .extend_from_slice(&[i, n + i, j, j, n + i, n + j]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_gradient_rounded_dir(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    c0: egui::Color32,
    c1: egui::Color32,
    vertical: bool,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let pts = rounded_pts(rect, radius);
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let color_at = |p: egui::Pos2| {
        let t = if vertical {
            (p.y - rect.top()) / h
        } else {
            let u = (p.x - rect.left()) / w;
            let v = (p.y - rect.top()) / h;
            (u + v) * 0.5
        };
        lerp_color(c0, c1, t.clamp(0.0, 1.0))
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
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_soft_shadow(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    color: egui::Color32,
    offset_y: f32,
    blur: f32,
) {
    if color.a() == 0 {
        return;
    }
    let mut shape = egui::epaint::RectShape::filled(
        rect.translate(egui::vec2(0.0, offset_y)),
        egui::CornerRadius::same(radius.round() as u8),
        color,
    );
    shape.blur_width = blur;
    painter.add(egui::Shape::Rect(shape));
}

/// 参考页左上径向辉光：radial-gradient(420px 180px at 0 -40px, var(--glow), transparent 70%)。
fn paint_top_glow_wash(
    painter: &egui::Painter,
    area: egui::Rect,
    glow: egui::Color32,
    strength: f32,
    radius: f32,
) {
    if area.width() <= 1.0 || area.height() <= 1.0 || strength <= 0.0 {
        return;
    }
    let wash =
        egui::Rect::from_min_size(area.min, egui::vec2(area.width(), area.height().min(210.0)));
    const NX: usize = 18;
    const NY: usize = 12;
    let cx = wash.left();
    let cy = wash.top() - 40.0;
    let mut mesh = egui::Mesh::default();
    for iy in 0..=NY {
        let y = wash.top() + wash.height() * (iy as f32 / NY as f32);
        let dy = (y - area.top()).max(0.0);
        let inset = if radius > 0.0 && dy < radius {
            radius - (radius * radius - (radius - dy) * (radius - dy)).sqrt()
        } else {
            0.0
        };
        for ix in 0..=NX {
            let x = area.left() + inset + (area.width() - 2.0 * inset) * (ix as f32 / NX as f32);
            let nx = (x - cx) / 210.0;
            let ny = (y - cy) / 90.0;
            let d = (nx * nx + ny * ny).sqrt();
            let t = (d / 0.70).min(1.0);
            let fall = (1.0 - t) * (1.0 - t);
            let col = fade_color(glow, strength * fall);
            mesh.vertices
                .push(egui::epaint::Vertex::untextured(egui::pos2(x, y), col));
        }
    }
    let row = (NX + 1) as u32;
    for iy in 0..NY as u32 {
        for ix in 0..NX as u32 {
            let a = iy * row + ix;
            mesh.indices
                .extend_from_slice(&[a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_dashed_round_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    color: egui::Color32,
) {
    if color.a() == 0 {
        return;
    }
    let pts = rounded_pts(rect, radius);
    const DASH: f32 = 4.5;
    const GAP: f32 = 3.5;
    let stroke = egui::Stroke::new(1.0, color);
    let perimeter = perimeter_len(&pts);
    let mut dist = 0.0_f32;
    let mut run: Vec<egui::Pos2> = Vec::new();
    let total = pts.len();
    for idx in 0..total {
        let a = pts[idx];
        let b = pts[(idx + 1) % total];
        let seg_len = a.distance(b);
        let steps = ((seg_len / 1.5).ceil() as usize).max(1);
        for s in 0..=steps {
            if idx > 0 && s == 0 {
                continue;
            }
            let d = dist + seg_len * (s as f32 / steps as f32);
            let phase = d % (DASH + GAP);
            let on = phase < DASH && d < perimeter;
            let p = a.lerp(b, s as f32 / steps as f32);
            if on {
                run.push(p);
            } else if run.len() >= 2 {
                painter.add(egui::Shape::line(std::mem::take(&mut run), stroke));
            } else {
                run.clear();
            }
        }
        dist += seg_len;
    }
    if run.len() >= 2 {
        painter.add(egui::Shape::line(run, stroke));
    }
}

fn perimeter_len(pts: &[egui::Pos2]) -> f32 {
    (0..pts.len())
        .map(|i| pts[i].distance(pts[(i + 1) % pts.len()]))
        .sum()
}

fn paint_round_line(
    painter: &egui::Painter,
    a: egui::Pos2,
    b: egui::Pos2,
    width: f32,
    color: egui::Color32,
) {
    if color.a() == 0 {
        return;
    }
    painter.line_segment([a, b], egui::Stroke::new(width, color));
    painter.circle_filled(a, width * 0.5, color);
    painter.circle_filled(b, width * 0.5, color);
}

fn view_pt(r: egui::Rect, x: f32, y: f32) -> egui::Pos2 {
    egui::pos2(
        r.left() + x / 24.0 * r.width(),
        r.top() + y / 24.0 * r.height(),
    )
}

/// 展开态大纲图标：`<path d="M4 6h16M4 12h16M4 18h10"/>`。
fn paint_menu_icon(painter: &egui::Painter, r: egui::Rect, color: egui::Color32) {
    let w = (2.0 * r.width() / 24.0).max(1.4);
    for (y, x2) in [(6.0, 20.0), (12.0, 20.0), (18.0, 14.0)] {
        paint_round_line(painter, view_pt(r, 4.0, y), view_pt(r, x2, y), w, color);
    }
}

/// 参考页 `OUTLINE_CARET_SVG`：`<path d="m9 6 6 6-6 6"/>` 圆角 `>` 箭头，按角度旋转（0° 向右、90° 向下）。
fn paint_caret_angle(
    painter: &egui::Painter,
    c: egui::Pos2,
    angle: f32,
    scale: f32,
    stroke_w: f32,
    color: egui::Color32,
) {
    let (sin, cos) = angle.sin_cos();
    let rot = |dx: f32, dy: f32| -> egui::Pos2 {
        let (dx, dy) = (dx * scale, dy * scale);
        egui::pos2(c.x + dx * cos - dy * sin, c.y + dx * sin + dy * cos)
    };
    let p0 = rot(-1.7, -3.4);
    let p1 = rot(1.8, 0.0);
    let p2 = rot(-1.7, 3.4);
    paint_round_line(painter, p0, p1, stroke_w, color);
    paint_round_line(painter, p1, p2, stroke_w, color);
}

/// 大纲空态图标：`M4 6h16M4 12h10M4 18h7`。
fn paint_empty_lines_icon(painter: &egui::Painter, r: egui::Rect, color: egui::Color32) {
    let w = (1.8 * r.width() / 24.0).max(1.3);
    for (y, x2) in [(6.0, 20.0), (12.0, 14.0), (18.0, 11.0)] {
        paint_round_line(painter, view_pt(r, 4.0, y), view_pt(r, x2, y), w, color);
    }
}

/// 大纲单行槽位高度（参考页 `.ol-link` 的 7px 上下内边距 + 一行文字）。
const OUTLINE_ROW_PITCH: f32 = 33.0;
/// 标题最多显示两行，仍放不下的部分用省略号收尾。
const OUTLINE_MAX_ROWS: usize = 2;
/// 文字上下内边距（参考页 `.ol-link{padding:7px 8px 7px 11px}`）。
const OUTLINE_ROW_PAD_Y: f32 = 7.0;
/// 行右侧留白 8 + 链接右内边距 8 + 箭头带宽 20 + 文字左内边距 11。
const OUTLINE_TEXT_INSET: f32 = 47.0;

/// 单行省略 galley（固定行高，不折行）。
fn single_line_galley(
    ctx: &egui::Context,
    text: String,
    font_id: egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> std::sync::Arc<egui::epaint::text::Galley> {
    ctx.fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::simple(text, font_id, color, f32::INFINITY);
        job.wrap.max_width = max_width.max(1.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        f.layout_job(job)
    })
}

/// 标题文字的可用宽度：整行宽度扣掉缩进与行内固定留白。
fn outline_text_width(list_w: f32, depth: usize) -> f32 {
    (list_w - OUTLINE_TEXT_INSET - outline_indent(depth)).max(1.0)
}

/// 最多两行的标题 galley。
///
/// 悬挂缩进不需要额外处理：整段左对齐在文字起点，续行自然与首行文字左缘对齐，
/// 不会退回行首把层级关系冲淡。
fn wrapped_title_galley(
    ctx: &egui::Context,
    text: String,
    font_id: egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> std::sync::Arc<egui::epaint::text::Galley> {
    ctx.fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::simple(text, font_id, color, f32::INFINITY);
        job.wrap.max_width = max_width.max(1.0);
        job.wrap.max_rows = OUTLINE_MAX_ROWS;
        // 不开 break_anywhere：epaint 会优先在空格 / CJK 边界断行，并且不会把
        // 「，。、）」这类不能出现在行首的标点甩到下一行（is_cjk_break_allowed）；
        // 整行一个候选都没有时才逐字断，所以不会溢出。
        f.layout_job(job)
    })
}

/// 一行槽位高度：文字实际高度 + 上下内边距，但不小于单行槽位。
fn outline_row_height(galley_h: f32) -> f32 {
    (galley_h + OUTLINE_ROW_PAD_Y * 2.0).max(OUTLINE_ROW_PITCH)
}

fn fnv_mix(key: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *key ^= *b as u64;
        *key = key.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// 每行槽位高度缓存：只有大纲内容、可用宽度或字体族变了才重新测量，
/// 否则 6000+ 标题每帧都要重新排版一遍。
#[derive(Clone)]
struct OutlineRowHeights {
    key: u64,
    heights: Vec<f32>,
}

/// 逐行测量槽位高度（带缓存）。
///
/// 一律按粗体测量：选中行会切粗体，按粗体量出来的行高对两种状态都够用；
/// 否则点一下标题行高就变，列表会跟着跳。
fn outline_row_heights(
    ctx: &egui::Context,
    cache_id: egui::Id,
    outline: &[OutlineItem],
    depths: &[usize],
    list_w: f32,
    has_bold_family: bool,
) -> Vec<f32> {
    let mut key = 0xcbf2_9ce4_8422_2325_u64; // FNV-1a 偏移基
    fnv_mix(&mut key, &list_w.to_bits().to_le_bytes());
    fnv_mix(&mut key, &[has_bold_family as u8]);
    for (i, item) in outline.iter().enumerate() {
        fnv_mix(&mut key, &[item.level]);
        fnv_mix(
            &mut key,
            &(depths.get(i).copied().unwrap_or(0) as u64).to_le_bytes(),
        );
        fnv_mix(&mut key, item.title.as_bytes());
    }

    if let Some(cached) = ctx.data(|d| d.get_temp::<OutlineRowHeights>(cache_id))
        && cached.key == key
    {
        return cached.heights;
    }

    let heights: Vec<f32> = outline
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let title = if item.title.trim().is_empty() {
                "未命名标题"
            } else {
                item.title.as_str()
            };
            let g = wrapped_title_galley(
                ctx,
                title.to_string(),
                outline_font(outline_font_size(item.level), true, has_bold_family),
                egui::Color32::WHITE,
                outline_text_width(list_w, depths.get(i).copied().unwrap_or(0)),
            );
            outline_row_height(g.size().y)
        })
        .collect();

    ctx.data_mut(|d| {
        d.insert_temp(
            cache_id,
            OutlineRowHeights {
                key,
                heights: heights.clone(),
            },
        )
    });
    heights
}

/// 参考页 `.ol-children{padding-left:13px}`：每多一层祖先缩进 +13px。
fn outline_indent(depth: usize) -> f32 {
    depth as f32 * 13.0
}

/// 按参考页 `buildOutlineTree` 的栈规则算每个大纲条目的树深度与父条目的下标。
/// 注意深度按「祖先层数」算（H1 下直接 H3 也只缩进一层），不是按 level 差。
fn outline_depths_and_parents(outline: &[OutlineItem]) -> (Vec<usize>, Vec<Option<usize>>) {
    let mut depths = vec![0usize; outline.len()];
    let mut parents = vec![None; outline.len()];
    let mut stack: Vec<(u8, usize)> = Vec::new();
    for (i, item) in outline.iter().enumerate() {
        while stack.last().is_some_and(|(lv, _)| *lv >= item.level) {
            stack.pop();
        }
        if let Some(&(_, p)) = stack.last() {
            parents[i] = Some(p);
            depths[i] = depths[p] + 1;
        }
        stack.push((item.level, i));
    }
    (depths, parents)
}

fn outline_font_size(level: u8) -> f32 {
    match level {
        1 => 14.0,
        2 => 13.5,
        _ => 13.0,
    }
}

/// 滚动跟随（对齐参考页 `updateScrollSpy`）：取「块顶边不超过视口顶 + `line_offset`」的最后一个标题，
/// 若所有标题都在阈值线之下则回落到第一个标题（对应参考页 `let id = hs[0].id`）。
pub fn outline_active_block(
    outline: &[OutlineItem],
    layout: &mut crate::editor::BlockLayout,
    scroll_offset: f32,
    line_offset: f32,
) -> Option<usize> {
    let pos = active_item_pos(
        outline.len(),
        |idx| layout.top(outline[idx].block),
        scroll_offset + line_offset,
    )?;
    outline.get(pos).map(|it| it.block)
}

fn active_item_pos(len: usize, mut top_of: impl FnMut(usize) -> f32, line_y: f32) -> Option<usize> {
    if len == 0 {
        return None;
    }
    // 第一个满足 top > line_y 的下标，回退一格即最后一个 top <= line_y 的条目。
    let mut lo = 0usize;
    let mut hi = len;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if top_of(mid) <= line_y {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Some(lo.saturating_sub(1))
}

/// 拖拽落到哪一行、落在该行上沿还是下沿，以及该落点是否合法。
/// 返回 `(目标大纲下标, 是否落在其后, 是否可放置)`。
fn outline_drop_target(
    outline: &[OutlineItem],
    mult: &[f32],
    tops: &[f32],
    full_rect: egui::Rect,
    pointer: egui::Pos2,
    src_idx: usize,
    heights: &[f32],
) -> Option<(usize, bool, bool)> {
    if outline.is_empty() || src_idx >= outline.len() {
        return None;
    }
    let src_level = outline[src_idx].level;
    // 源章节在「大纲下标空间」里的终点：遇到同级/更高级标题即结束。
    let src_end = outline[src_idx + 1..]
        .iter()
        .position(|it| it.level <= src_level)
        .map(|off| src_idx + 1 + off)
        .unwrap_or(outline.len());

    let mut chosen: Option<(usize, bool)> = None;
    let mut last_visible: Option<usize> = None;
    for i in 0..outline.len() {
        let m = mult.get(i).copied().unwrap_or(1.0);
        if m <= 0.5 {
            continue;
        }
        let top = full_rect.top() + tops.get(i).copied().unwrap_or(0.0);
        let h = heights.get(i).copied().unwrap_or(OUTLINE_ROW_PITCH) * m;
        last_visible = Some(i);
        // 指针在更上面的空档：插到该行前面。
        if pointer.y < top {
            chosen = Some((i, false));
            break;
        }
        // 落在这一行上半 → 插到它前面；下半 → 插到它后面。
        if pointer.y < top + h * 0.5 {
            chosen = Some((i, false));
            break;
        }
        if pointer.y <= top + h {
            chosen = Some((i, true));
            break;
        }
    }
    let (ti, after) = chosen.or_else(|| last_visible.map(|i| (i, true)))?;
    // 不能把章节拖进自己或自己的子章节里。
    let valid = !(ti >= src_idx && ti < src_end);
    Some((ti, after, valid))
}

/// 侧栏悬停提示的内容：标题行带 `Hn` 徽标 + 拖拽说明，按钮类只有单行文字。
#[derive(Clone)]
struct OutlineTipReq {
    id: egui::Id,
    text: String,
    hint: Option<&'static str>,
    level: Option<u8>,
    pos: egui::Pos2,
}

#[derive(Clone, Default)]
struct OutlineTipState {
    hover_id: Option<egui::Id>,
    hover_since: f64,
    fade: f32,
    tip: Option<OutlineTipReq>,
}

/// 自绘主题化悬停提示（替代 egui 默认的灰白小框）：
/// 停留 160ms 后淡入，移出/按下/开始拖拽时淡出；画在 `Order::Tooltip` 层，不拦截鼠标。
fn outline_tip_show(
    ctx: &egui::Context,
    pal: &OutlinePalette,
    has_bold_family: bool,
    req: Option<OutlineTipReq>,
    allow: bool,
) {
    const SHOW_DELAY: f64 = 0.16;
    let key = egui::Id::unique("markd_outline_hover_tip_v1");
    let mut st = ctx
        .data(|d| d.get_temp::<OutlineTipState>(key))
        .unwrap_or_default();
    let now = ctx.input(|i| i.time);
    let dt = ctx.input(|i| i.unstable_dt).clamp(0.0, 0.05);
    let req = if allow { req } else { None };

    if let Some(req) = &req {
        if st.hover_id != Some(req.id) {
            st.hover_id = Some(req.id);
            st.hover_since = now;
            st.fade = 0.0;
        }
        st.tip = Some(req.clone());
    } else {
        st.hover_id = None;
    }

    let ready = req.is_some() && st.hover_id.is_some() && now - st.hover_since >= SHOW_DELAY;
    let target = if ready { 1.0 } else { 0.0 };
    if st.fade < target {
        st.fade = (st.fade + dt / 0.12).min(target);
        ctx.request_repaint();
    } else if st.fade > target {
        st.fade = (st.fade - dt / 0.10).max(target);
        if st.fade > 0.0 {
            ctx.request_repaint();
        }
    }
    if req.is_some() && !ready {
        let remain = (SHOW_DELAY - (now - st.hover_since)).max(0.001);
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(remain as f32));
    }

    if st.fade > 0.002
        && let Some(tip) = &st.tip
    {
        draw_outline_tip(ctx, pal, has_bold_family, tip, st.fade);
    }
    if st.fade <= 0.002 && req.is_none() {
        st.tip = None;
    }
    ctx.data_mut(|d| d.insert_temp(key, st));
}

fn draw_outline_tip(
    ctx: &egui::Context,
    pal: &OutlinePalette,
    has_bold_family: bool,
    tip: &OutlineTipReq,
    fade: f32,
) {
    let t = 1.0 - (1.0 - fade.clamp(0.0, 1.0)).powi(3);
    let alpha = t;
    let layer = egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("markd_outline_hover_tip_layer"),
    );
    let painter = ctx.layer_painter(layer);
    let screen = ctx.content_rect();
    let clamp_pos = |x: f32, y: f32, w: f32, h: f32| -> egui::Pos2 {
        let x = x.clamp(
            screen.left() + 6.0,
            (screen.right() - w - 6.0).max(screen.left() + 6.0),
        );
        let y = y.clamp(
            screen.top() + 6.0,
            (screen.bottom() - h - 6.0).max(screen.top() + 6.0),
        );
        egui::pos2(x, y + (1.0 - t) * 4.0)
    };
    let paint_card = |rect: egui::Rect| {
        let shadow = if pal.dark {
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, (120.0 * alpha) as u8)
        } else {
            egui::Color32::from_rgba_unmultiplied(40, 30, 80, (42.0 * alpha) as u8)
        };
        let card_bg = if pal.dark {
            // 深色主题：浮层比侧栏底略亮一档，保持“浮在表面之上”的层次。
            mix_color(pal.card_bg, pal.hover_bg, 0.55)
        } else {
            pal.card_bg
        };
        paint_soft_shadow(&painter, rect, 10.0, shadow, 4.0, 16.0);
        paint_crisp_fill(&painter, rect, 10.0, fade_color(card_bg, alpha));
        paint_crisp_stroke(&painter, rect, 10.0, 1.0, fade_color(pal.pill_line, alpha));
    };

    // 标题行提示：左侧紫色渐变竖条 + Hn 徽标 + 标题（最多两行）+ 拖拽说明。
    if let (Some(level), Some(hint)) = (tip.level, tip.hint) {
        let ink = fade_color(pal.ink, alpha);
        let hint_c = fade_color(pal.ink_soft, alpha);
        let mut job = egui::text::LayoutJob::simple(
            tip.text.clone(),
            outline_font(12.5, true, has_bold_family),
            ink,
            f32::INFINITY,
        );
        job.wrap.max_width = 238.0;
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = true;
        let title_g = ctx.fonts_mut(|f| f.layout_job(job));
        let badge_g = single_line_galley(
            ctx,
            format!("H{level}"),
            outline_font(9.5, true, has_bold_family),
            fade_color(pal.primary, alpha),
            32.0,
        );
        let hint_g = single_line_galley(
            ctx,
            hint.to_string(),
            egui::FontId::proportional(10.5),
            hint_c,
            260.0,
        );
        const PAD_Y: f32 = 9.0;
        const PAD_L: f32 = 17.0;
        const PAD_R: f32 = 11.0;
        let badge_w = (badge_g.size().x + 10.0).max(24.0);
        let badge_h = 18.0_f32;
        let top_h = badge_h.max(title_g.size().y);
        let top_w = badge_w + 7.0 + title_g.size().x;
        let hint_w = 17.0 + hint_g.size().x;
        let inner_w = top_w.max(hint_w).clamp(84.0, 280.0);
        let card_w = inner_w + PAD_L + PAD_R;
        let card_h = PAD_Y * 2.0 + top_h + 5.0 + hint_g.size().y;
        let pos = clamp_pos(tip.pos.x + 14.0, tip.pos.y + 18.0, card_w, card_h);
        let rect = egui::Rect::from_min_size(pos, egui::vec2(card_w, card_h));
        paint_card(rect);

        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 7.0, rect.top() + 8.0),
            egui::vec2(3.0, (rect.height() - 16.0).max(4.0)),
        );
        paint_gradient_rounded_dir(
            &painter,
            bar,
            1.5,
            fade_color(pal.primary, alpha),
            fade_color(pal.primary2, alpha),
            true,
        );

        let content_x = rect.left() + PAD_L;
        let badge_rect = egui::Rect::from_min_size(
            egui::pos2(content_x, rect.top() + PAD_Y + (top_h - badge_h) * 0.5),
            egui::vec2(badge_w, badge_h),
        );
        paint_crisp_fill(&painter, badge_rect, 6.0, fade_color(pal.glow, alpha));
        painter.galley(
            egui::pos2(
                badge_rect.center().x - badge_g.size().x * 0.5,
                badge_rect.center().y - badge_g.size().y * 0.5,
            ),
            badge_g,
            fade_color(pal.primary, alpha),
        );
        let title_x = badge_rect.right() + 7.0;
        painter.galley(
            egui::pos2(
                title_x,
                rect.top() + PAD_Y + (top_h - title_g.size().y) * 0.5,
            ),
            title_g,
            ink,
        );
        let hint_y = rect.top() + PAD_Y + top_h + 5.0;
        let dot_x = content_x + 3.0;
        let dot_y = hint_y + hint_g.size().y * 0.5;
        for dx in [0.0_f32, 4.0] {
            for dy in [-2.5_f32, 0.0, 2.5] {
                painter.circle_filled(
                    egui::pos2(dot_x + dx, dot_y + dy),
                    1.0,
                    fade_color(pal.primary, alpha * 0.72),
                );
            }
        }
        painter.galley(egui::pos2(content_x + 12.0, hint_y), hint_g, hint_c);
        return;
    }

    // 按钮类提示：单行圆角小卡片。
    let ink = fade_color(pal.ink, alpha);
    let g = single_line_galley(
        ctx,
        tip.text.clone(),
        egui::FontId::proportional(11.5),
        ink,
        220.0,
    );
    let card_w = (g.size().x + 24.0).max(60.0);
    let card_h = g.size().y + 16.0;
    let pos = clamp_pos(tip.pos.x + 12.0, tip.pos.y + 16.0, card_w, card_h);
    let rect = egui::Rect::from_min_size(pos, egui::vec2(card_w, card_h));
    paint_card(rect);
    painter.galley(
        egui::pos2(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        ink,
    );
}

/// 大纲面板：保留虚拟化（只排版视口内的行）以支撑 6000+ 标题不卡帧，
/// 外观与交互动效对齐参考网页 `.outline`。
pub fn outline_panel(
    ui: &mut egui::Ui,
    outline: &[OutlineItem],
    theme: &Theme,
    actions: &mut Vec<SideAction>,
    folded: &std::collections::HashSet<usize>,
    fold_toggles: &mut Vec<usize>,
) -> OutlinePanelOut {
    outline_panel_ex(
        ui,
        outline,
        theme,
        actions,
        folded,
        fold_toggles,
        OutlinePanelState::default(),
    )
}

pub fn outline_panel_ex(
    ui: &mut egui::Ui,
    outline: &[OutlineItem],
    theme: &Theme,
    actions: &mut Vec<SideAction>,
    folded: &std::collections::HashSet<usize>,
    fold_toggles: &mut Vec<usize>,
    state: OutlinePanelState,
) -> OutlinePanelOut {
    let ctx = ui.ctx().clone();
    let pal = OutlinePalette::from_theme(theme);
    let outer = ui.available_rect_before_wrap();
    ui.allocate_rect(outer, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(outer, 11.0, pal.bg);
    paint_top_glow_wash(painter, outer.shrink(0.5), pal.glow, 0.85, 10.5);

    let foldable = foldable_outline_items(outline);
    let (depths, parents) = outline_depths_and_parents(outline);
    let last_click_id = ui.scope_id().with("outline_last_click");
    let last_click = ctx
        .data(|d| d.get_temp::<Option<usize>>(last_click_id))
        .flatten();
    let can_fold_all = !foldable.is_empty();
    let all_col = all_outline_collapsed(outline, folded);
    let has_bold_family = ctx.fonts(|f| {
        f.definitions()
            .families
            .contains_key(&egui::FontFamily::Name("markd-bold".into()))
    });
    let mut tip_req: Option<OutlineTipReq> = None;

    // ---------------- 头部 .outline-h（16px 16px 12px，图标 27×27，位置不变） ----------------
    const HEADER_H: f32 = 55.0;

    let icon_cy = outer.top() + 16.0 + 13.5;
    let icon_left = outer.left() + 16.0;
    let base_icon_rect = egui::Rect::from_center_size(
        egui::pos2(icon_left + 13.5, icon_cy),
        egui::vec2(27.0, 27.0),
    );
    let btn_id = ui.scope_id().with("outline_collapse_all_btn");
    let mut btn_resp = ui.interact(base_icon_rect, btn_id, Sense::click());
    let hover_t = ctx.animate_bool_with_time(
        btn_id.with("hover"),
        can_fold_all && btn_resp.hovered(),
        0.20,
    );
    let press_t = ctx.animate_bool_with_time(
        btn_id.with("press"),
        can_fold_all && btn_resp.is_pointer_button_down_on(),
        0.12,
    );
    let grad_t = if all_col && can_fold_all {
        1.0
    } else {
        hover_t
    };
    let lift = -1.0 * hover_t;
    let scale_down = 1.0 - 0.10 * press_t;
    let mut icon_rect = base_icon_rect.translate(egui::vec2(0.0, lift));
    if (scale_down - 1.0).abs() > 0.001 {
        icon_rect = icon_rect.shrink(27.0 * (1.0 - scale_down) * 0.5);
    }
    let disabled_alpha = if can_fold_all { 1.0 } else { 0.45 };
    let default_btn_bg = pal.hover_bg;

    if can_fold_all {
        if grad_t > 0.01 {
            paint_soft_shadow(
                painter,
                icon_rect,
                9.0,
                fade_color(pal.glow, grad_t * disabled_alpha),
                5.0,
                12.0,
            );
        } else if !pal.dark {
            paint_soft_shadow(
                painter,
                icon_rect,
                9.0,
                egui::Color32::from_rgba_unmultiplied(40, 52, 110, 20),
                2.0,
                7.0,
            );
        }
    }
    painter.rect_filled(icon_rect, 9.0, fade_color(default_btn_bg, disabled_alpha));
    if grad_t > 0.001 {
        paint_gradient_rounded_dir(
            painter,
            icon_rect,
            9.0,
            mix_color(default_btn_bg, pal.primary, grad_t),
            mix_color(default_btn_bg, pal.primary2, grad_t),
            false,
        );
    }
    if grad_t < 0.98 {
        paint_crisp_stroke(
            painter,
            icon_rect,
            9.0,
            1.0,
            fade_color(pal.line, (1.0 - grad_t) * disabled_alpha),
        );
    }
    // 头部图标始终为参考页三横线图标 `M4 6h16M4 12h16M4 18h10`（截图同款）。
    let icon_box = egui::Rect::from_center_size(icon_rect.center(), egui::vec2(14.0, 14.0));
    let icon_color = fade_color(
        lerp_color(pal.primary, egui::Color32::WHITE, grad_t),
        disabled_alpha,
    );
    paint_menu_icon(painter, icon_box, icon_color);

    let tip = if all_col {
        "展开全部大纲"
    } else {
        "折叠全部子标题"
    };
    if can_fold_all {
        if btn_resp.hovered() {
            let pos = ctx
                .input(|i| i.pointer.hover_pos())
                .unwrap_or_else(|| base_icon_rect.center());
            tip_req = Some(OutlineTipReq {
                id: btn_resp.id,
                text: tip.to_string(),
                hint: None,
                level: None,
                pos,
            });
        }
        btn_resp = btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    // 右侧计数胶囊 .outline-count：显示标题总数（与参考页 hs.length 一致，折叠子标题时不减少）。
    let count_str = outline.len().to_string();
    let count_fg = pal.primary;
    let count_galley = single_line_galley(
        &ctx,
        count_str,
        outline_font(10.5, true, has_bold_family),
        count_fg,
        80.0,
    );
    let badge_w = (count_galley.size().x + 14.0).max(21.0);
    let badge_rect = egui::Rect::from_center_size(
        egui::pos2(outer.right() - 16.0 - badge_w * 0.5, icon_cy),
        egui::vec2(badge_w, 19.0),
    );
    paint_crisp_fill(painter, badge_rect, 10.0, pal.glow);
    painter.galley(
        egui::pos2(
            badge_rect.center().x - count_galley.size().x * 0.5,
            badge_rect.center().y - count_galley.size().y * 0.5,
        ),
        count_galley,
        count_fg,
    );

    // 标题「文档大纲」：位置固定，不随折叠隐藏。
    let title_x = base_icon_rect.right() + 9.0;
    let title_max_w = (badge_rect.left() - 8.0 - title_x).max(0.0);
    if title_max_w > 4.0 {
        let tp = painter.with_clip_rect(egui::Rect::from_min_max(
            egui::pos2(title_x, base_icon_rect.top() - 2.0),
            egui::pos2(badge_rect.left(), base_icon_rect.bottom() + 2.0),
        ));
        let g = single_line_galley(
            &ctx,
            "文档大纲".to_string(),
            outline_font(12.5, true, has_bold_family),
            pal.ink,
            title_max_w,
        );
        tp.galley(egui::pos2(title_x, icon_cy - g.size().y * 0.5), g, pal.ink);
    }

    // ---------------- 列表区（对齐 .ol-children 0.3s cubic-bezier 高度与淡入淡出） ----------------
    let list_outer = egui::Rect::from_min_max(
        egui::pos2(outer.left(), outer.top() + HEADER_H),
        egui::pos2(outer.right(), outer.bottom()),
    );
    let bg_resp = ui.interact(
        list_outer,
        ui.scope_id().with("outline_bg_ctx"),
        Sense::click(),
    );
    let list_inner = egui::Rect::from_min_max(
        egui::pos2(list_outer.left() + 10.0, list_outer.top() + 2.0),
        egui::pos2(
            list_outer.right() - 10.0,
            (list_outer.bottom() - 12.0).max(list_outer.top() + 2.0),
        ),
    );
    // 滚动区本身向右扩到卡片边缘内侧 1px，让悬浮滚动条贴着导航窗格盒子右缘；
    // 列表内容仍按 `list_inner`（右缘留 10px）排版，行悬停/选中底色与文字宽度不变。
    let scroll_rect = egui::Rect::from_min_max(
        list_inner.min,
        egui::pos2(
            (outer.right() - 1.0).max(list_inner.left() + 1.0),
            list_inner.bottom(),
        ),
    );
    // 每行槽位高度按标题实际行数定：长标题占两行，短标题仍是单行。
    let heights = outline_row_heights(
        &ctx,
        ui.scope_id().with("outline_row_heights"),
        outline,
        &depths,
        list_inner.width(),
        has_bold_family,
    );

    // 父标题折叠动画进度（仅父标题调用 egui 动画缓存；子项开合倍率由 outline_row_progress 乘算）。
    let mut fold_t = vec![0.0_f32; outline.len()];
    for &i in &foldable {
        let raw = ctx.animate_bool_with_time(
            ui.scope_id().with(("outline_parent_fold_anim", i)),
            folded.contains(&i),
            0.30,
        );
        fold_t[i] = outline_ease(raw);
    }
    let (mult, tops) = outline_row_progress(outline, &|i| fold_t[i], &heights);
    let total_h = match (tops.last(), mult.last(), heights.last()) {
        (Some(&last_top), Some(&last_mult), Some(&last_h)) => last_top + last_h * last_mult,
        _ => 0.0,
    };
    // 大纲拖拽重排状态：跨帧记在 ctx temp 里，避免因为 virtualization 跳过源行就丢状态。
    let drag_id = ui.scope_id().with("outline_drag_state");
    let mut drag: Option<(usize, usize)> = ctx
        .data(|d| d.get_temp::<Option<(usize, usize)>>(drag_id))
        .flatten();
    if let Some((si, sb)) = drag
        && outline.get(si).map(|it| it.block) != Some(sb)
    {
        drag = None;
    }
    let mut outline_move: Option<OutlineMove> = None;
    // 动画 id 固定在父 ui 作用域上：滚动区内部子 Ui 的 scope_id 不适合做跨帧缓存键。
    let ghost_anim_id = ui.scope_id().with("outline_drag_ghost");
    let drop_ind_id = ui.scope_id().with("outline_drop_ind");
    if outline.is_empty() {
        paint_outline_empty(ui, list_inner, &pal, &ctx);
    } else {
        let active_idx = state
            .active_block
            .and_then(|b| outline.iter().position(|it| it.block == b));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(scroll_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        apply_outline_scroll_style(&mut child, &pal);
        egui::ScrollArea::vertical()
            // 横向不按内容宽度收缩视口，否则悬浮滚动条会贴到内容右缘而不是滚动区右缘。
            .auto_shrink([false, false])
            .id_salt("outline_list_scroll")
            .show_viewport(&mut child, |ui, view| {
                // 内容宽度保持原列表宽度（右侧 10px 内边距留给滑块，不与行底色重叠）。
                let (full_rect, _) = ui.allocate_exact_size(
                    egui::vec2(list_inner.width(), total_h.max(1.0)),
                    Sense::hover(),
                );
                let view_top = full_rect.top() + view.min.y;
                let view_bot = view_top + view.height();

                for i in 0..outline.len() {
                    let slot_h = heights[i] * mult[i];
                    let row_y = full_rect.top() + tops[i];
                    if slot_h < 0.8 || row_y + slot_h < view_top || row_y > view_bot {
                        continue;
                    }
                    let item = &outline[i];
                    let has_child = outline
                        .get(i + 1)
                        .map(|n| n.level > item.level)
                        .unwrap_or(false);
                    let is_folded = folded.contains(&i);
                    let is_on = active_idx == Some(i);
                    let is_drag_source = drag.is_some_and(|(si, _)| si == i);
                    let mut alpha = mult[i].clamp(0.0, 1.0);
                    if is_drag_source {
                        // 原槽位压淡作为占位，避免看起来像两份标题同时存在。
                        alpha *= 0.38;
                    }
                    let interact_ok = mult[i] > 0.98;

                    let indent = outline_indent(depths[i]);
                    let shift_x = -7.0 * (1.0 - alpha);
                    // 参考页 `.ol-children{padding-left:13px}`：整行（含悬停/选中底色）
                    // 从所属层级缩进后的左缘开始，右侧仍贴到列表内缘。
                    let row_rect = egui::Rect::from_min_max(
                        egui::pos2(full_rect.left() + indent + shift_x, row_y + 1.0),
                        egui::pos2(full_rect.right(), (row_y + slot_h - 1.0).max(row_y + 2.0)),
                    );
                    // 参考页 `.ol-caret`：行首 18px 宽的箭头按钮，叶子节点留同位占位。
                    let fold_center = egui::pos2(row_rect.left() + 9.0, row_rect.center().y);
                    let fold_rect =
                        egui::Rect::from_center_size(fold_center, egui::vec2(18.0, 24.0));
                    let link_left = row_rect.left() + 18.0 + 2.0;
                    let link_right = row_rect.right() - 8.0;

                    let slot_id = ui.scope_id().with(("outline_row_slot", i));
                    let (slot_resp, fold_resp) = if interact_ok {
                        let sr = ui.interact(row_rect, slot_id, Sense::click_and_drag());
                        let fr = if has_child {
                            Some(ui.interact(fold_rect, slot_id.with("fold"), Sense::click()))
                        } else {
                            None
                        };
                        (Some(sr), fr)
                    } else {
                        (None, None)
                    };

                    let row_hover = slot_resp.as_ref().is_some_and(|r| r.hovered())
                        || fold_resp.as_ref().is_some_and(|r| r.hovered());
                    let hover_t =
                        ctx.animate_bool_with_time(slot_id.with("hover"), row_hover, 0.18);
                    let active_t = ctx.animate_bool_with_time(slot_id.with("on"), is_on, 0.22);
                    let fold_hov = fold_resp.as_ref().is_some_and(|r| r.hovered());
                    let fold_hov_t =
                        ctx.animate_bool_with_time(slot_id.with("fold_hov"), fold_hov, 0.18);
                    let fold_press_t = ctx.animate_bool_with_time(
                        slot_id.with("fold_press"),
                        fold_resp
                            .as_ref()
                            .is_some_and(|r| r.is_pointer_button_down_on()),
                        0.12,
                    );
                    // 箭头角度：0°（向右 >）→ 90°（向下 ⌄），0.26s 与参考页一致。
                    let rot_t =
                        ctx.animate_bool_with_time(slot_id.with("caret_rot"), !is_folded, 0.26);

                    // 行内所有绘制裁剪到当前行槽位，折叠中途不溢出到相邻行。
                    let slot_clip = egui::Rect::from_min_max(
                        egui::pos2(row_rect.left() - 4.0, row_y),
                        egui::pos2(row_rect.right() + 4.0, row_y + slot_h),
                    )
                    .intersect(ui.clip_rect());
                    let rp = ui.painter().with_clip_rect(slot_clip);

                    if active_t > 0.01 {
                        let shadow_c = if pal.dark {
                            egui::Color32::from_rgba_unmultiplied(
                                0,
                                0,
                                0,
                                (64.0 * active_t * alpha) as u8,
                            )
                        } else {
                            egui::Color32::from_rgba_unmultiplied(
                                20,
                                30,
                                60,
                                (18.0 * active_t * alpha) as u8,
                            )
                        };
                        paint_soft_shadow(&rp, row_rect, 9.0, shadow_c, 1.0, 3.0);
                    }
                    if hover_t > 0.005 {
                        paint_crisp_fill(&rp, row_rect, 9.0, fade_color(pal.pill, hover_t * alpha));
                    }
                    if active_t > 0.005 {
                        paint_crisp_fill(
                            &rp,
                            row_rect,
                            9.0,
                            fade_color(pal.hover_bg, active_t * alpha),
                        );
                        paint_crisp_stroke(
                            &rp,
                            row_rect,
                            9.0,
                            1.0,
                            fade_color(pal.pill_line, active_t * alpha),
                        );
                    }
                    if active_t > 0.02 {
                        // 参考页 `.ol-link::before`：贴在链接左侧的 3×14 渐变竖条。
                        let bh = 14.0 * active_t * alpha;
                        let bar = egui::Rect::from_center_size(
                            egui::pos2(link_left + 1.5, row_rect.center().y),
                            egui::vec2(3.0, bh),
                        );
                        paint_gradient_rounded_dir(
                            &rp,
                            bar,
                            1.5,
                            fade_color(pal.primary, alpha),
                            fade_color(pal.primary2, alpha),
                            true,
                        );
                    }

                    let fsize = outline_font_size(item.level);
                    // link 内边距 padding: 7px 8px 7px 11px，文字起点在箭头右侧 11px。
                    let text_x = link_left + 11.0;
                    let text_max_w = (link_right - 8.0 - text_x).max(1.0);
                    // 大纲正文用高对比墨色：一级标题最深，子标题用 ink_soft，
                    // 不再用偏淡的 muted（浅色下 #9aa3b8 在白底上发灰、显得模糊）。
                    let base_color = if item.level == 1 {
                        pal.ink
                    } else {
                        pal.ink_soft
                    };
                    let text_color = fade_color(
                        lerp_color(base_color, pal.primary, hover_t.max(active_t)),
                        alpha,
                    );
                    let text_painter = rp.with_clip_rect(
                        egui::Rect::from_min_max(
                            egui::pos2(link_left, row_rect.top() - 2.0),
                            egui::pos2(link_right, row_rect.bottom() + 2.0),
                        )
                        .intersect(slot_clip),
                    );
                    let display_title = if item.title.trim().is_empty() {
                        "未命名标题".to_string()
                    } else {
                        item.title.clone()
                    };
                    let galley = wrapped_title_galley(
                        &ctx,
                        display_title,
                        outline_font(fsize, is_on || item.level == 1, has_bold_family),
                        text_color,
                        text_max_w,
                    );
                    // 对齐物理像素栅格，避免半像素落点让侧栏小字发虚。
                    let ppp = ctx.pixels_per_point();
                    let snap = |v: f32| (v * ppp).round() / ppp;
                    let text_pos = egui::pos2(
                        snap(text_x),
                        snap(row_rect.center().y - galley.size().y * 0.5),
                    );
                    text_painter.galley(text_pos, galley, text_color);
                    // 悬停时右缘浮出 2×3 拖拽握点：提示这一行可以按住重排章节。
                    if hover_t > 0.01 && !is_drag_source {
                        let grip_a = hover_t * 0.62 * alpha;
                        let gx = row_rect.right() - 11.0;
                        let gy = row_rect.center().y;
                        let grip_c =
                            fade_color(lerp_color(pal.muted, pal.primary, hover_t), grip_a);
                        for dx in [-2.2_f32, 2.2] {
                            for dy in [-4.2_f32, 0.0, 4.2] {
                                rp.circle_filled(egui::pos2(gx + dx, gy + dy), 1.15, grip_c);
                            }
                        }
                    }

                    let mut caret_clicked = false;
                    if has_child {
                        // 参考页 .ol-caret：默认灰色 muted（折叠时不再整条紫化），
                        // 悬停才变主题色并带 hover_bg 圆角底 + pill_line 内描边。
                        let idle_caret = mix_color(pal.muted, pal.bg, 0.16);
                        if fold_hov_t > 0.01 && interact_ok {
                            let bg_r = fold_rect;
                            paint_crisp_fill(
                                &rp,
                                bg_r,
                                6.0,
                                fade_color(pal.hover_bg, fold_hov_t * alpha),
                            );
                            paint_crisp_stroke(
                                &rp,
                                bg_r,
                                6.0,
                                1.0,
                                fade_color(pal.pill_line, fold_hov_t * alpha),
                            );
                        }
                        let chev_c =
                            fade_color(lerp_color(idle_caret, pal.primary, fold_hov_t), alpha);
                        let press_scale = 1.0 - 0.12 * fold_press_t;
                        paint_caret_angle(
                            &rp,
                            fold_center,
                            outline_ease(rot_t) * std::f32::consts::FRAC_PI_2,
                            press_scale,
                            1.55,
                            chev_c,
                        );
                        if let Some(fr) = fold_resp {
                            let fr = fr.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if fr.hovered() && drag.is_none() {
                                let pos = ctx
                                    .input(|i| i.pointer.hover_pos())
                                    .unwrap_or_else(|| fold_rect.center());
                                tip_req = Some(OutlineTipReq {
                                    id: fr.id,
                                    text: if is_folded {
                                        "展开子标题".to_string()
                                    } else {
                                        "折叠子标题".to_string()
                                    },
                                    hint: None,
                                    level: None,
                                    pos,
                                });
                            }
                            if fr.clicked() {
                                // 参考页：点箭头只切换折叠并清空「上次点击的标题」。
                                ctx.data_mut(|d| d.insert_temp(last_click_id, None::<usize>));
                                fold_toggles.push(i);
                                caret_clicked = true;
                            }
                            if fr.secondary_clicked() {
                                actions.push(SideAction::OutlineContext(None));
                            }
                        }
                    }
                    if let Some(sr) = slot_resp {
                        let drag_started = sr.drag_started();
                        let clicked = sr.clicked();
                        let secondary = sr.secondary_clicked();
                        if drag_started {
                            drag = Some((i, item.block));
                            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                        }
                        if clicked && !caret_clicked && drag.is_none() {
                            // 严格对齐参考页 `.ol-link` 点击语义：
                            // · 第一次点（或换了一个标题）：定位；若该节点已折叠则先展开子标题；
                            // · 再次点同一标题：父标题折叠/展开自己的子标题；末级标题折叠/展开所属父标题。
                            let is_repeat = last_click == Some(item.block);
                            ctx.data_mut(|d| {
                                d.insert_temp(last_click_id, Some(item.block));
                            });
                            if !is_repeat && is_folded {
                                fold_toggles.push(i);
                            }
                            if is_repeat {
                                if has_child {
                                    fold_toggles.push(i);
                                } else if let Some(p) = parents[i] {
                                    fold_toggles.push(p);
                                }
                            }
                            actions.push(SideAction::Jump(item.block));
                        }
                        if secondary {
                            actions.push(SideAction::OutlineContext(Some(item.block)));
                        }
                        let row_id = sr.id;
                        let row_hovered = sr.hovered() && drag.is_none();
                        let _ = sr.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if row_hovered {
                            let pos = ctx
                                .input(|i| i.pointer.hover_pos())
                                .unwrap_or_else(|| row_rect.center());
                            tip_req = Some(OutlineTipReq {
                                id: row_id,
                                text: if item.title.trim().is_empty() {
                                    "未命名标题".to_string()
                                } else {
                                    item.title.clone()
                                },
                                hint: Some("按住拖动可重排章节"),
                                level: Some(item.level),
                                pos,
                            });
                        }
                    }
                }

                // ---------------- 章节拖拽：落点指示、浮动卡片、松手提交 ----------------
                // 松手帧把动画状态复位，下次拖动才能重新淡入，而不是直接跳成 1。
                let ghost_fade = ctx.animate_bool_with_time(ghost_anim_id, drag.is_some(), 0.12);
                if let Some((src_idx, src_block)) = drag {
                    let pointer =
                        ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()));
                    let primary_down = ctx.input(|i| i.pointer.primary_down());
                    let released = ctx
                        .input(|i| i.pointer.button_released(egui::PointerButton::Primary))
                        || !primary_down;
                    let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
                    let drop_at = pointer.and_then(|p| {
                        if !list_outer.contains(p) {
                            return None;
                        }
                        outline_drop_target(outline, &mult, &tops, full_rect, p, src_idx, &heights)
                            .map(|(ti, after, valid)| (p, ti, after, valid))
                    });
                    if cancel || released {
                        if !cancel && let Some((_, ti, after, true)) = drop_at {
                            outline_move = Some(OutlineMove {
                                from_block: src_block,
                                to_block: outline[ti].block,
                                after,
                            });
                        }
                        drag = None;
                    } else {
                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                        if let Some((_, ti, after, valid)) = drop_at {
                            let top = full_rect.top() + tops[ti];
                            let h = heights[ti] * mult[ti];
                            let y = if after { top + h } else { top };
                            let x0 = list_inner.left() + 6.0;
                            let x1 = list_inner.right() - 4.0;
                            let ind_key = drop_ind_id.with((ti, after));
                            let ind_t = ctx
                                .animate_bool_with_time(ind_key, true, 0.14)
                                .clamp(0.06, 1.0);
                            let pnt = ui
                                .painter()
                                .with_clip_rect(list_inner.intersect(ui.clip_rect()));
                            let line = egui::Rect::from_min_max(
                                egui::pos2(x0 + 4.0, y - 1.0),
                                egui::pos2(x1, y + 1.0),
                            );
                            if valid {
                                let glow = egui::Rect::from_min_max(
                                    egui::pos2(x0 + 4.0, y - 3.0),
                                    egui::pos2(x1, y + 3.0),
                                );
                                paint_soft_shadow(
                                    &pnt,
                                    glow,
                                    2.0,
                                    fade_color(pal.glow, 0.8 * ind_t),
                                    0.0,
                                    6.0,
                                );
                                paint_gradient_rounded_dir(
                                    &pnt,
                                    line,
                                    1.0,
                                    fade_color(pal.primary, ind_t),
                                    fade_color(pal.primary2, ind_t),
                                    false,
                                );
                                pnt.circle_filled(
                                    egui::pos2(x0 + 4.0, y),
                                    4.0,
                                    fade_color(pal.primary, ind_t),
                                );
                                pnt.circle_filled(
                                    egui::pos2(x0 + 4.0, y),
                                    1.8,
                                    fade_color(egui::Color32::WHITE, ind_t),
                                );
                            } else {
                                paint_crisp_fill(
                                    &pnt,
                                    line,
                                    1.0,
                                    fade_color(pal.muted, 0.55 * ind_t),
                                );
                                pnt.text(
                                    egui::pos2(x1, y - 4.0),
                                    egui::Align2::RIGHT_BOTTOM,
                                    "不能移到自身章节内",
                                    egui::FontId::proportional(10.0),
                                    fade_color(pal.muted, 0.9 * ind_t),
                                );
                            }
                        }
                        // 浮动拖拽卡片：跟手 + 软阴影 + 紫色级别徽标，松手即落到指示线位置。
                        if let Some(p) = pointer
                            && let Some(item) = outline.get(src_idx)
                        {
                            let fade = ghost_fade;
                            let title = if item.title.trim().is_empty() {
                                "未命名标题".to_string()
                            } else {
                                item.title.clone()
                            };
                            let g = single_line_galley(
                                &ctx,
                                title,
                                outline_font(12.5, true, has_bold_family),
                                pal.ink,
                                168.0,
                            );
                            let badge = format!("H{}", item.level);
                            let badge_galley = single_line_galley(
                                &ctx,
                                badge,
                                outline_font(9.5, true, has_bold_family),
                                pal.primary,
                                30.0,
                            );
                            let badge_w = (badge_galley.size().x + 10.0).max(24.0);
                            let card_w = (badge_w + g.size().x + 30.0).clamp(118.0, 224.0);
                            let card_h = 32.0_f32;
                            let screen = ctx.content_rect();
                            let mut pos = p + egui::vec2(15.0, 15.0 + (1.0 - fade) * 4.0);
                            pos.x = pos.x.clamp(
                                screen.left() + 4.0,
                                (screen.right() - card_w - 4.0).max(screen.left() + 4.0),
                            );
                            pos.y = pos.y.clamp(
                                screen.top() + 4.0,
                                (screen.bottom() - card_h - 4.0).max(screen.top() + 4.0),
                            );
                            let card = egui::Rect::from_min_size(pos, egui::vec2(card_w, card_h));
                            let layer = egui::LayerId::new(
                                egui::Order::Tooltip,
                                egui::Id::unique("outline_drag_ghost"),
                            );
                            let gp = ctx.layer_painter(layer);
                            let shadow = if pal.dark {
                                egui::Color32::from_rgba_unmultiplied(0, 0, 0, (90.0 * fade) as u8)
                            } else {
                                egui::Color32::from_rgba_unmultiplied(
                                    40,
                                    30,
                                    80,
                                    (40.0 * fade) as u8,
                                )
                            };
                            paint_soft_shadow(&gp, card, 9.0, shadow, 3.0, 12.0);
                            paint_gradient_rounded_dir(
                                &gp,
                                card,
                                9.0,
                                fade_color(mix_color(pal.hover_bg, pal.card_bg, 0.25), fade),
                                fade_color(pal.card_bg, fade),
                                true,
                            );
                            paint_crisp_stroke(
                                &gp,
                                card,
                                9.0,
                                1.0,
                                fade_color(pal.pill_line, fade),
                            );
                            let bar = egui::Rect::from_min_size(
                                egui::pos2(card.left() + 7.0, card.top() + 8.0),
                                egui::vec2(3.0, card.height() - 16.0),
                            );
                            paint_gradient_rounded_dir(
                                &gp,
                                bar,
                                1.5,
                                fade_color(pal.primary, fade),
                                fade_color(pal.primary2, fade),
                                true,
                            );
                            let badge_rect = egui::Rect::from_center_size(
                                egui::pos2(card.left() + 18.0 + badge_w * 0.5, card.center().y),
                                egui::vec2(badge_w, 18.0),
                            );
                            paint_crisp_fill(&gp, badge_rect, 6.0, fade_color(pal.glow, fade));
                            gp.galley(
                                egui::pos2(
                                    badge_rect.center().x - badge_galley.size().x * 0.5,
                                    badge_rect.center().y - badge_galley.size().y * 0.5,
                                ),
                                badge_galley,
                                fade_color(pal.primary, fade),
                            );
                            let text_x = badge_rect.right() + 7.0;
                            let clip = egui::Rect::from_min_max(
                                egui::pos2(text_x, card.top() + 1.0),
                                egui::pos2(card.right() - 8.0, card.bottom() - 1.0),
                            );
                            gp.with_clip_rect(clip).galley(
                                egui::pos2(text_x, card.center().y - g.size().y * 0.5),
                                g,
                                fade_color(pal.ink, fade),
                            );
                        }
                        ctx.request_repaint();
                    }
                }
            });
        if bg_resp.secondary_clicked() {
            actions.push(SideAction::OutlineContext(None));
        }
    }
    ctx.data_mut(|d| d.insert_temp(drag_id, drag));

    let tip_allow = drag.is_none() && !ctx.input(|i| i.pointer.any_down());
    outline_tip_show(&ctx, &pal, has_bold_family, tip_req, tip_allow);

    OutlinePanelOut {
        toggle_all: if btn_resp.clicked() && can_fold_all {
            Some(!all_col)
        } else {
            None
        },
        move_section: outline_move,
    }
}

/// `.outline-empty` 空态：虚线圆角 14 外框 + 38×38 图标块 + 两行居中文案。
fn paint_outline_empty(
    ui: &egui::Ui,
    list_inner: egui::Rect,
    pal: &OutlinePalette,
    ctx: &egui::Context,
) {
    if list_inner.height() < 24.0 || list_inner.width() < 40.0 {
        return;
    }
    let box_h = 138.0_f32.min(list_inner.height() - 8.0);
    let empty_rect = egui::Rect::from_min_size(
        egui::pos2(list_inner.left() + 8.0, list_inner.top() + 18.0),
        egui::vec2((list_inner.width() - 16.0).max(20.0), box_h),
    )
    .intersect(list_inner);
    if empty_rect.height() < 30.0 {
        return;
    }
    let p = ui.painter();
    paint_crisp_fill(p, empty_rect, 14.0, mix_color(pal.bg, pal.hover_bg, 0.55));
    paint_dashed_round_rect(p, empty_rect.shrink(0.5), 13.5, pal.line_strong);

    let tile = egui::Rect::from_center_size(
        egui::pos2(empty_rect.center().x, empty_rect.top() + 24.0 + 19.0),
        egui::vec2(38.0, 38.0),
    );
    paint_crisp_fill(p, tile, 12.0, pal.pill);
    paint_empty_lines_icon(
        p,
        egui::Rect::from_center_size(tile.center(), egui::vec2(18.0, 18.0)),
        pal.muted,
    );
    for (k, line) in ["添加标题后", "自动生成文档大纲"].into_iter().enumerate() {
        let g = single_line_galley(
            ctx,
            line.to_string(),
            egui::FontId::proportional(11.5),
            pal.muted,
            (empty_rect.width() - 16.0).max(10.0),
        );
        let y = tile.bottom() + 9.0 + 9.5 + k as f32 * 19.5;
        p.galley(
            egui::pos2(
                empty_rect.center().x - g.size().x * 0.5,
                y - g.size().y * 0.5,
            ),
            g,
            pal.muted,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // OutlineItem / HashSet 由 use super::* 带入

    fn item(level: u8, title: &str, block: usize) -> OutlineItem {
        OutlineItem {
            level,
            title: title.to_string(),
            block,
        }
    }

    /// 大纲滚动条必须走主题色：轨道用卡片底色，静止/悬停/拖动三档滑块都由
    /// `theme.dim` 的透明度推导，不能落回 egui 默认的近黑前景色。
    #[test]
    fn outline_scrollbar_uses_theme_colors() {
        let ctx = egui::Context::default();
        let theme = crate::theme::Theme::get(crate::theme::ThemeKind::Light);
        let pal = OutlinePalette::from_theme(&theme);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(220.0, 260.0),
                )),
                ..Default::default()
            },
            |ui| {
                apply_outline_scroll_style(ui, &pal);
                let visuals = ui.visuals();
                assert_eq!(visuals.extreme_bg_color, pal.bg);
                assert_eq!(visuals.widgets.inactive.fg_stroke.color, pal.line_strong);
                assert_eq!(visuals.widgets.hovered.fg_stroke.color, pal.line_strong);
                assert_eq!(visuals.widgets.active.fg_stroke.color, pal.line_strong);
                assert_ne!(
                    visuals.widgets.active.fg_stroke.color,
                    egui::Color32::BLACK,
                    "拖动中的滑块不应是纯黑"
                );
                assert!(ui.spacing().scroll.floating);
                assert_eq!(ui.spacing().scroll.floating_width, 6.0);
            },
        );
        out.textures_delta.clear();
    }

    /// 折叠某个标题后，它的所有下级条目都隐藏，其余条目照常显示。
    #[test]
    fn outline_fold_hides_children_only() {
        let outline = vec![
            item(1, "一章", 0),
            item(2, "1.1", 1),
            item(2, "1.2", 2),
            item(1, "二章", 3),
            item(2, "2.1", 4),
        ];
        let mut folded = HashSet::new();
        folded.insert(0);
        let vis = outline_visibility(&outline, &folded);
        assert_eq!(vis, vec![true, false, false, true, true]);
        folded.insert(3);
        let vis = outline_visibility(&outline, &folded);
        assert_eq!(vis, vec![true, false, false, true, false]);
        folded.clear();
        assert!(outline_visibility(&outline, &folded).iter().all(|v| *v));
    }

    /// 抽出一帧里画出来的文本，按纵坐标排序：`(文本, 文本占据的矩形)`。
    /// Label 以 `rect.left_top()` 为基准绘制，所以 `pos + galley 尺寸` 就是它的命中区。
    fn painted_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        // 只统计「绘制时未被裁剪」的列表行：列表滚动视口的裁剪矩形止于面板底部
        // 内边距，悬浮提示 / 拖拽卡片画在更外层（裁剪到整个面板），按裁剪底边
        // 过滤掉；头部标题与计数胶囊位于顶部固定栏，单独保留。
        let mut out: Vec<(String, egui::Rect)> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let r = egui::Rect::from_min_size(t.pos, t.galley.size());
                    let in_list = cs.clip_rect.max.y < 252.0;
                    let in_header = r.center().y < 45.0;
                    (cs.clip_rect.contains_rect(r) && (in_list || in_header))
                        .then(|| (t.galley.text().to_string(), r))
                }
                _ => None,
            })
            .collect();
        out.sort_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y));
        out
    }

    fn title_num(label: &str) -> usize {
        label["标题 ".len()..].parse().expect("标题序号")
    }

    /// 无头跑大纲面板：一帧一次 `run_ui`，返回画出的文本矩形与面板产生的动作。
    /// 时间必须逐帧推进：egui 的滚轮是跨帧平滑的，`time` 不动画面就永远停不稳。
    struct Harness {
        ctx: egui::Context,
        theme: crate::theme::Theme,
        time: f64,
        toggles: Vec<usize>,
        last_move: Option<OutlineMove>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                ctx: egui::Context::default(),
                theme: crate::theme::Theme::get(crate::theme::ThemeKind::Light),
                time: 0.0,
                toggles: Vec::new(),
                last_move: None,
            }
        }

        fn frame(
            &mut self,
            outline: &[OutlineItem],
            folded: &HashSet<usize>,
            events: Vec<egui::Event>,
        ) -> (Vec<(String, egui::Rect)>, Vec<SideAction>) {
            self.time += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(220.0, 260.0),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let Self {
                ctx,
                theme,
                toggles,
                last_move,
                ..
            } = self;
            toggles.clear();
            *last_move = None;
            let mut out = ctx.run_ui(input, |ui| {
                egui::Panel::left("sidebar")
                    .exact_size(220.0)
                    .show(ui, |ui| {
                        *last_move =
                            outline_panel(ui, outline, theme, &mut actions, folded, toggles)
                                .move_section;
                    });
            });
            let texts = painted_texts(&out.shapes);
            out.textures_delta.clear();
            (texts, actions)
        }

        /// 滚 `dy` 像素并等画面停稳，返回稳定后的画面（`dy = 0` 表示只等不动）。
        fn scroll_and_settle(
            &mut self,
            outline: &[OutlineItem],
            folded: &HashSet<usize>,
            dy: f32,
        ) -> Vec<(String, egui::Rect)> {
            if dy != 0.0 {
                self.frame(
                    outline,
                    folded,
                    vec![
                        egui::Event::PointerMoved(egui::pos2(100.0, 150.0)),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0.0, dy),
                            phase: egui::TouchPhase::Move,
                            source: egui::MouseWheelSource::Wheel,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            let mut prev = self.frame(outline, folded, Vec::new()).0;
            for _ in 0..600 {
                let next = self.frame(outline, folded, Vec::new()).0;
                if next == prev && !self.ctx.input(|i| i.is_scrolling()) {
                    return next;
                }
                prev = next;
            }
            panic!("滚动 600 帧后画面还没稳定");
        }

        /// 点一下（移动 + 按下 + 松开，同一帧）。
        fn click(
            &mut self,
            outline: &[OutlineItem],
            folded: &HashSet<usize>,
            pos: egui::Pos2,
        ) -> (Vec<(String, egui::Rect)>, Vec<SideAction>) {
            self.frame(
                outline,
                folded,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    },
                ],
            )
        }
    }

    /// 行内可点候选：屏幕上完整可见的标题行。
    fn clickable(shown: &[(String, egui::Rect)]) -> Vec<(String, egui::Rect)> {
        shown
            .iter()
            .filter(|(t, r)| t.starts_with("标题 ") && r.top() > 40.0 && r.bottom() < 240.0)
            .cloned()
            .collect()
    }

    /// 虚拟化后「看到的行 = 点得到的行」：500 个标题只排版视口内那几行，
    /// 每滚一屏点中间那行，拿到的块下标必须就是那一行的标题。
    /// 视口区间算错（偏移一行、行高与实际排版不符）都会在这里露出来。
    #[test]
    fn virtualized_outline_clicks_the_row_you_see() {
        let outline: Vec<OutlineItem> = (0..500)
            .map(|i| OutlineItem {
                level: 1,
                title: format!("标题 {i}"),
                block: i * 3,
            })
            .collect();
        let folded = HashSet::new();
        let mut h = Harness::new();

        let shown = h.scroll_and_settle(&outline, &folded, 0.0);
        let nums: Vec<usize> = shown
            .iter()
            .filter(|(t, _)| t.starts_with("标题 "))
            .map(|(t, _)| title_num(t))
            .collect();
        assert!(
            nums.len() >= 2 && nums.len() < 30,
            "只该排版视口内的行，实际 {} 行",
            nums.len()
        );
        assert!(
            nums.windows(2).all(|w| w[1] == w[0] + 1),
            "屏幕上的行应当连续：{nums:?}"
        );

        for round in 0..6 {
            let dy = if round == 0 { 0.0 } else { -600.0 };
            let shown = h.scroll_and_settle(&outline, &folded, dy);
            let cands = clickable(&shown);
            assert!(!cands.is_empty(), "第 {round} 轮没有可点的行");
            let (label, rect) = cands[cands.len() / 2].clone();
            let num = title_num(&label);
            let (again, actions) = h.click(&outline, &folded, rect.center());
            assert_eq!(again, shown, "第 {round} 轮画面还在动，行位置读不稳");
            assert_eq!(
                actions,
                vec![SideAction::Jump(num * 3)],
                "点「{label}」(y={:.1}) 应跳到块 {}",
                rect.center().y,
                num * 3
            );
        }
    }

    /// 折叠后行号要跳过隐藏行：每 10 个二级标题挂在一个一级标题下，折叠全部一级后
    /// 屏幕上必须只剩一级标题，且点谁跳谁的块。
    #[test]
    fn folded_outline_rows_map_to_the_right_items() {
        let outline: Vec<OutlineItem> = (0..300)
            .map(|i| OutlineItem {
                level: if i % 10 == 0 { 1 } else { 2 },
                title: format!("标题 {i}"),
                block: i * 3,
            })
            .collect();
        let folded: HashSet<usize> = (0..300).step_by(10).collect();
        let mut h = Harness::new();

        for round in 0..3 {
            let dy = if round == 0 { 0.0 } else { -300.0 };
            let shown = h.scroll_and_settle(&outline, &folded, dy);
            let nums: Vec<usize> = clickable(&shown)
                .iter()
                .map(|(t, _)| title_num(t))
                .collect();
            assert!(
                nums.iter().all(|n| n % 10 == 0),
                "折叠后只剩一级标题：{nums:?}"
            );
            assert!(
                nums.windows(2).all(|w| w[1] == w[0] + 10),
                "可见行该按 0,10,20… 连续：{nums:?}"
            );
            let (label, rect) = clickable(&shown).pop().expect("有可点的行");
            let num = title_num(&label);
            let (_, actions) = h.click(&outline, &folded, rect.center());
            assert_eq!(
                actions,
                vec![SideAction::Jump(num * 3)],
                "点「{label}」应跳到块 {}",
                num * 3
            );
        }
    }

    /// 参考页链接点击语义：第一次点只定位（折叠态则先展开）；再次点同一标题才折叠，
    /// 第三次再点同一标题展开；末级标题再次点击折叠所属父级。
    #[test]
    fn outline_row_repeat_click_toggles_like_reference() {
        let outline = vec![
            item(1, "章", 0),
            item(2, "节", 1),
            item(3, "小节", 2),
            item(1, "另一章", 3),
        ];
        let mut folded = HashSet::new();
        let mut h = Harness::new();
        let shown = h.scroll_and_settle(&outline, &folded, 0.0);
        let find = |shown: &[(String, egui::Rect)], title: &str| -> egui::Pos2 {
            shown
                .iter()
                .find(|(t, _)| t == title)
                .map(|(_, r)| r.center())
                .expect("应画出标题")
        };
        // 点行首箭头：第一次点就折叠，且不跳转。
        let row = shown
            .iter()
            .find(|(t, _)| t == "章")
            .map(|(_, r)| *r)
            .expect("应画出父标题");
        let caret = egui::pos2(row.left() - 22.0, row.center().y);
        let (_, actions) = h.click(&outline, &folded, caret);
        assert!(actions.is_empty(), "点箭头不应跳转");
        assert_eq!(h.toggles, vec![0], "点箭头第一次就应折叠");
        // 第一次点父标题文字：只跳转，不折叠。
        let pos = find(&shown, "章");
        let (_, actions) = h.click(&outline, &folded, pos);
        assert_eq!(actions, vec![SideAction::Jump(0)]);
        assert!(h.toggles.is_empty(), "第一次点标题只定位");
        // 再次点同一标题：折叠父标题。
        let (_, actions) = h.click(&outline, &folded, pos);
        assert_eq!(actions, vec![SideAction::Jump(0)]);
        assert_eq!(h.toggles, vec![0], "再次点同一父标题应折叠");
        folded.insert(0);
        // 折叠态第一次再点：先展开。
        let shown = h.scroll_and_settle(&outline, &folded, 0.0);
        let (_, actions) = h.click(&outline, &folded, find(&shown, "章"));
        assert_eq!(actions, vec![SideAction::Jump(0)]);
        assert_eq!(h.toggles, vec![0], "折叠态点击应先展开");
        folded.remove(&0);
        // 点末级「小节」两次：第二次折叠它所属的父级「节」。
        // 重置上次点击记录以免受前一次「章」影响。
        h.frame(&outline, &folded, Vec::new());
        let shown = h.scroll_and_settle(&outline, &folded, 0.0);
        let leaf = find(&shown, "小节");
        let (_, _) = h.click(&outline, &folded, leaf);
        assert!(h.toggles.is_empty(), "末级标题第一次只定位");
        let (_, _) = h.click(&outline, &folded, leaf);
        assert_eq!(h.toggles, vec![1], "再次点末级标题应折叠所属父级");
    }

    #[test]
    fn outline_palette_and_typography_follow_reference() {
        let light = crate::theme::Theme::get(crate::theme::ThemeKind::Light);
        let dark = crate::theme::Theme::get(crate::theme::ThemeKind::Dark);
        for t in [&light, &dark] {
            let pal = OutlinePalette::from_theme(t);
            assert!(pal.primary.b() > pal.primary.r(), "大纲强调色应为紫色系");
            assert_ne!(pal.primary, t.accent, "不能再用 VS Code 蓝色 accent");
            assert_ne!(pal.primary2, pal.primary, "渐变副色应与主色有层次差");
            assert_eq!(pal.bg, t.bg, "大纲底色应与主编辑区同步");
            assert_eq!(pal.bg, outline_bg_color(t));
            assert_eq!(pal.line, outline_border_color(t));
        }
        let lp = OutlinePalette::from_theme(&light);
        assert_eq!(
            lp.primary,
            egui::Color32::from_rgb(99, 102, 241),
            "浅色主色应严格等于参考页 #6366f1"
        );
        assert_eq!(lp.primary2, egui::Color32::from_rgb(139, 92, 246));
        assert_eq!(
            lp.bg,
            egui::Color32::from_rgb(255, 255, 255),
            "浅色大纲底色应同步主编辑区 #FFFFFF"
        );
        assert_eq!(
            crate::theme::Theme::get(crate::theme::ThemeKind::Dark).bg,
            egui::Color32::from_rgb(30, 30, 30),
            "深色大纲底色也应同步主编辑区 #1E1E1E"
        );
        assert_ne!(
            lp.hover_bg, lp.pill,
            "浅色选中卡片（纯白）应与悬停胶囊底色有区分"
        );
        assert_eq!(outline_indent(0), 0.0);
        assert_eq!(outline_indent(1), 13.0);
        assert_eq!(outline_indent(2), 26.0);
        let outline = vec![
            item(1, "章", 0),
            item(2, "节", 1),
            item(2, "节二", 2),
            item(3, "小节", 3),
        ];
        let (depths, parents) = outline_depths_and_parents(&outline);
        assert_eq!(depths, vec![0, 1, 1, 2]);
        assert_eq!(parents, vec![None, Some(0), Some(0), Some(2)]);
        assert_eq!(outline_font_size(1), 14.0);
        assert_eq!(outline_font_size(2), 13.5);
        assert_eq!(outline_font_size(3), 13.0);
    }

    #[test]
    fn active_item_pos_scroll_spy_threshold_and_fallback() {
        let tops = [0.0, 100.0, 250.0, 400.0];
        assert_eq!(active_item_pos(4, |i| tops[i], 260.0), Some(2));
        assert_eq!(active_item_pos(4, |i| tops[i], 120.0), Some(1));
        assert_eq!(active_item_pos(4, |i| tops[i], 20.0), Some(0));
        assert_eq!(active_item_pos(0, |i| tops[i], 20.0), None);
    }

    fn run_outline_once(
        ctx: &egui::Context,
        theme: &Theme,
        outline: &[OutlineItem],
        state: OutlinePanelState,
        events: Vec<egui::Event>,
    ) -> (Vec<(String, egui::Pos2)>, OutlinePanelOut) {
        let mut out_info = OutlinePanelOut::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(220.0, 420.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                egui::Panel::left("sidebar")
                    .exact_size(220.0)
                    .show(ui, |ui| {
                        out_info = outline_panel_ex(
                            ui,
                            outline,
                            theme,
                            &mut Vec::new(),
                            &HashSet::new(),
                            &mut Vec::new(),
                            state,
                        );
                    });
            },
        );
        let texts = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.pos + t.galley.rect.size() * 0.5,
                )),
                _ => None,
            })
            .collect();
        out.textures_delta.clear();
        (texts, out_info)
    }

    #[test]
    fn header_button_toggles_all_headings_without_collapsing_sidebar() {
        let ctx = egui::Context::default();
        let theme = crate::theme::Theme::get(crate::theme::ThemeKind::Light);
        let outline = vec![
            item(1, "第一章", 0),
            item(2, "小节一", 1),
            item(1, "第二章", 2),
            item(2, "小节二", 3),
        ];
        let (texts, o1) =
            run_outline_once(&ctx, &theme, &outline, OutlinePanelState::default(), vec![]);
        let title_pos = texts
            .iter()
            .find(|(t, _)| t == "文档大纲")
            .map(|(_, p)| *p)
            .expect("应画出「文档大纲」标题");
        assert!(texts.iter().any(|(t, _)| t == "第一章"));
        assert!(texts.iter().any(|(t, _)| t == "小节一"));
        assert_eq!(o1.toggle_all, None);

        let mut left_x = 0.0_f32;
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(220.0, 420.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::Panel::left("sidebar")
                    .exact_size(220.0)
                    .show(ui, |ui| {
                        left_x = ui.available_rect_before_wrap().left();
                    });
            },
        );
        let icon_c = egui::pos2(left_x + 16.0 + 13.5, title_pos.y);
        let _ = run_outline_once(
            &ctx,
            &theme,
            &outline,
            OutlinePanelState::default(),
            vec![egui::Event::PointerMoved(icon_c)],
        );
        let mut toggle_req = None;
        for pressed in [true, false] {
            let ev = vec![egui::Event::PointerButton {
                pos: icon_c,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }];
            let (_, o) = run_outline_once(&ctx, &theme, &outline, OutlinePanelState::default(), ev);
            if o.toggle_all.is_some() {
                toggle_req = o.toggle_all;
            }
        }
        assert_eq!(
            toggle_req,
            Some(true),
            "未全折叠时点头部图标应请求折叠全部子标题"
        );

        // 全部折叠后：头部标题与一级标题条目始终照常显示。
        let (ctexts, _) =
            run_outline_once(&ctx, &theme, &outline, OutlinePanelState::default(), vec![]);
        assert!(ctexts.iter().any(|(t, _)| t == "文档大纲"));
        assert!(ctexts.iter().any(|(t, _)| t == "第一章"));

        // 空态：按钮禁用不发出 toggle_all，空态虚线卡片文案照常画出。
        let (etexts, eo) =
            run_outline_once(&ctx, &theme, &[], OutlinePanelState::default(), vec![]);
        assert_eq!(eo.toggle_all, None);
        for expect in ["添加标题后", "自动生成文档大纲"] {
            assert!(
                etexts.iter().any(|(t, _)| t == expect),
                "空态应画出「{expect}」"
            );
        }
    }

    #[test]
    fn collapse_all_helpers_and_animated_metrics_match_reference() {
        let outline = vec![
            item(1, "A", 0),
            item(2, "A1", 1),
            item(3, "A1a", 2),
            item(2, "A2", 3),
            item(1, "B", 4),
        ];
        assert_eq!(foldable_outline_items(&outline), vec![0, 1]);
        let mut folded = HashSet::from([0]);
        assert!(
            !all_outline_collapsed(&outline, &folded),
            "只折了 A 不算全折叠"
        );
        folded.insert(1);
        assert!(all_outline_collapsed(&outline, &folded));
        folded.insert(4);
        assert!(all_outline_collapsed(&outline, &folded));

        let (mult, tops) =
            outline_row_progress(&outline, &|i| if i == 0 { 1.0 } else { 0.0 }, &[33.0; 5]);
        assert_eq!(mult, vec![1.0, 0.0, 0.0, 0.0, 1.0]);
        assert_eq!(tops, vec![0.0, 33.0, 33.0, 33.0, 33.0]);

        let (mult2, _) =
            outline_row_progress(&outline, &|i| if i == 1 { 1.0 } else { 0.0 }, &[33.0; 5]);
        assert_eq!(mult2, vec![1.0, 1.0, 0.0, 1.0, 1.0]);

        assert!((outline_ease(0.0)).abs() < 1e-6);
        assert!((outline_ease(1.0) - 1.0).abs() < 1e-6);
        assert!(outline_ease(0.5) > 0.9, "CSS (.22,1,.36,1) 前快后慢");
    }

    /// 大纲拖拽重排：按住标题行拖到另一行上半/下半松手，产出对应章节移动请求；
    /// 拖到自己的子章节上视为非法落点，不产生请求；拖动过程中有 H 级别浮动卡片。
    #[test]
    fn outline_drag_reports_section_move_and_rejects_own_child() {
        let outline = vec![item(1, "章 A", 0), item(2, "节 A1", 2), item(1, "章 B", 5)];
        let folded = HashSet::new();
        let mut h = Harness::new();
        let shown = h.scroll_and_settle(&outline, &folded, 0.0);
        let pos = |title: &str| {
            shown
                .iter()
                .find(|(t, _)| t == title)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("应画出「{title}」"))
        };
        let a = pos("章 A");
        let b = pos("章 B");

        // 按下 A，先拖过阈值离开原行，再拖到 B 的下半区（= 放到 B 之后）。
        h.frame(&outline, &folded, vec![egui::Event::PointerMoved(a)]);
        h.frame(
            &outline,
            &folded,
            vec![egui::Event::PointerButton {
                pos: a,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
        );
        let _ = h.frame(
            &outline,
            &folded,
            vec![egui::Event::PointerMoved(a + egui::vec2(0.0, 12.0))],
        );
        let target = egui::pos2(110.0, b.y + 10.0);
        let (drag_texts, _) = h.frame(&outline, &folded, vec![egui::Event::PointerMoved(target)]);
        assert!(
            drag_texts.iter().filter(|(t, _)| t == "章 A").count() >= 2,
            "拖动中除原槽位外还应有一张跟手的浮动卡片：{drag_texts:?}"
        );
        let (_, actions) = h.frame(
            &outline,
            &folded,
            vec![egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(
            h.last_move,
            Some(OutlineMove {
                from_block: 0,
                to_block: 5,
                after: true,
            }),
            "拖到 B 下半区应请求把 A 整节移到 B 之后"
        );
        assert!(actions.is_empty(), "拖拽松手不应再触发点击跳转");

        // 把 A 拖到自己的子章节 A1 上：非法落点，松手不产生移动。
        let _ = h.frame(&outline, &folded, vec![]);
        let (_, _) = h.frame(&outline, &folded, vec![]);
        h.frame(&outline, &folded, vec![egui::Event::PointerMoved(a)]);
        h.frame(
            &outline,
            &folded,
            vec![egui::Event::PointerButton {
                pos: a,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
        );
        let _ = h.frame(
            &outline,
            &folded,
            vec![egui::Event::PointerMoved(a + egui::vec2(0.0, 12.0))],
        );
        let a1 = pos("节 A1");
        let bad = egui::pos2(110.0, a1.y);
        let (_, _) = h.frame(&outline, &folded, vec![egui::Event::PointerMoved(bad)]);
        let (_, _) = h.frame(
            &outline,
            &folded,
            vec![egui::Event::PointerButton {
                pos: bad,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(h.last_move, None, "不能把章节拖进自己的子章节内");
    }

    /// 长标题最多排两行并以省略号收尾；短标题仍是单行且不截断。
    #[test]
    fn long_title_wraps_to_two_rows_and_elides() {
        let ctx = font_ctx();
        let font = outline_font(13.0, true, false);

        let short =
            wrapped_title_galley(&ctx, "短标题".to_string(), font.clone(), pal_white(), 200.0);
        assert_eq!(short.rows.len(), 1, "短标题应只占一行");
        assert!(!short.elided, "短标题不应被截断");

        let long_text = "当前系统存在的问题及改进方向，包括性能瓶颈、代码维护成本以及用户体验等方面需要重点解决的问题";
        let long = wrapped_title_galley(
            &ctx,
            long_text.to_string(),
            font.clone(),
            pal_white(),
            120.0,
        );
        assert_eq!(
            long.rows.len(),
            2,
            "长标题应排满两行：{:?}",
            long.rows.len()
        );
        assert!(long.elided, "两行放不下时应用省略号收尾");
        assert!(
            long.size().x <= 120.0 + 1.0,
            "两行都不应超出可用宽度：{}",
            long.size().x
        );
    }

    /// 悬挂缩进：续行左缘与首行左缘对齐，不会退回行首。
    #[test]
    fn wrapped_title_lines_share_the_same_left_edge() {
        let ctx = font_ctx();
        let font = outline_font(13.0, true, false);
        let text = "当前系统存在的问题及改进方向，包括性能瓶颈、代码维护成本以及用户体验";
        let g = wrapped_title_galley(&ctx, text.to_string(), font, pal_white(), 120.0);
        assert!(g.rows.len() >= 2, "应至少排两行");
        let first = g.rows[0].pos.x;
        for (k, row) in g.rows.iter().enumerate() {
            assert!(
                (row.pos.x - first).abs() < 0.01,
                "第 {k} 行左缘应与首行对齐（悬挂缩进）：{} vs {first}",
                row.pos.x
            );
        }
    }

    /// 槽位高度只在标题真的折行时变高，单行标题保持原高度。
    #[test]
    fn row_heights_grow_only_for_wrapped_titles() {
        let ctx = font_ctx();
        let outline = vec![
            item(1, "短", 0),
            item(
                2,
                "当前系统存在的问题及改进方向，包括性能瓶颈、代码维护成本以及用户体验等方面需要重点解决的问题",
                1,
            ),
        ];
        let (depths, _) = outline_depths_and_parents(&outline);
        let heights = outline_row_heights(
            &ctx,
            egui::Id::unique("test_heights"),
            &outline,
            &depths,
            200.0,
            false,
        );
        assert_eq!(heights.len(), 2);
        assert_eq!(heights[0], OUTLINE_ROW_PITCH, "单行标题保持单行槽位");
        assert!(
            heights[1] > OUTLINE_ROW_PITCH,
            "折行标题应更高：{}",
            heights[1]
        );
    }

    /// 行高缓存：内容与宽度不变时直接复用，宽度变了才重算。
    #[test]
    fn row_heights_cache_reuses_until_width_changes() {
        let ctx = font_ctx();
        let outline = vec![item(1, "标题", 0)];
        let (depths, _) = outline_depths_and_parents(&outline);
        let id = egui::Id::unique("test_heights_cache");
        let a = outline_row_heights(&ctx, id, &outline, &depths, 200.0, false);
        let b = outline_row_heights(&ctx, id, &outline, &depths, 200.0, false);
        assert_eq!(a, b, "同宽度应命中缓存");
        // 宽度变窄到放不下，槽位高度必须跟着重算。
        let narrow = outline_row_heights(&ctx, id, &outline, &depths, 30.0, false);
        assert_eq!(narrow.len(), 1);
        assert!(narrow[0] >= OUTLINE_ROW_PITCH);
    }

    /// 变高行下「看到的行 = 点得到的行」：长标题与短标题混排时，
    /// 虚拟化偏移仍要落在正确的那一行。
    #[test]
    fn variable_height_rows_still_click_the_row_you_see() {
        let long = "当前系统存在的问题及改进方向，包括性能瓶颈、代码维护成本以及用户体验等方面需要重点解决的问题";
        let outline: Vec<OutlineItem> = (0..120)
            .map(|i| OutlineItem {
                level: 1,
                title: if i % 3 == 0 {
                    long.to_string()
                } else {
                    format!("标题 {i}")
                },
                block: i * 2,
            })
            .collect();
        let folded = HashSet::new();
        let mut h = Harness::new();

        for round in 0..4 {
            let dy = if round == 0 { 0.0 } else { -400.0 };
            let shown = h.scroll_and_settle(&outline, &folded, dy);
            let cands = clickable(&shown);
            assert!(!cands.is_empty(), "第 {round} 轮没有可点的行");
            let (label, rect) = cands[cands.len() / 2].clone();
            let (_, actions) = h.click(&outline, &folded, rect.center());
            // 长标题的 galley 文本是全文，取不到「标题 N」序号，只校验短标题行。
            if let Some(num) = label
                .strip_prefix("标题 ")
                .and_then(|n| n.parse::<usize>().ok())
            {
                assert_eq!(
                    actions,
                    vec![SideAction::Jump(num * 2)],
                    "点「{label}」应跳到块 {}",
                    num * 2
                );
            }
        }
    }

    fn pal_white() -> egui::Color32 {
        egui::Color32::WHITE
    }

    /// 排版要字体：egui 的 Context 要先跑过至少一帧才会建好字体表。
    fn font_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(220.0, 260.0),
                )),
                ..Default::default()
            },
            |_| {},
        );
        out.textures_delta.clear();
        ctx
    }
}
