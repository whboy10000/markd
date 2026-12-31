//! 云盘主页视觉基础：调色板、自绘图标、按钮与绘制辅助。

use super::*;

pub(super) const GREEN: Color32 = Color32::from_rgb(22, 163, 74);
pub(super) const RED: Color32 = Color32::from_rgb(209, 73, 73);

pub(super) fn is_dark(theme: &Theme) -> bool {
    theme.kind.is_dark()
}

/// 上传文件时的文件选择框：官方云盘只允许挑 Markdown 文件；
/// 自定义云盘不加过滤，任意格式都能选（兼容数据备份等文件）。
pub(super) fn pick_upload_files(state: &CloudUiState) -> Option<Vec<std::path::PathBuf>> {
    let dialog = rfd::FileDialog::new();
    let dialog = if state.is_official_active() {
        dialog.add_filter("Markdown", &["md", "markdown"])
    } else {
        dialog
    };
    dialog.pick_files()
}

/// 两个颜色按比例混合（t=0 → a，t=1 → b）。
pub(super) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// 取颜色并指定透明度（叠在页面底色上形成浅色底）。
pub(super) fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 页面内卡片 / 输入框的底色（比 bg 略沉一档，深浅主题都成立）。
pub(super) fn surface(theme: &Theme) -> Color32 {
    if is_dark(theme) {
        theme.panel
    } else {
        Color32::WHITE
    }
}

/// 细分隔线颜色。
pub(super) fn hairline(theme: &Theme) -> Color32 {
    if is_dark(theme) {
        theme.border
    } else {
        theme.table_line
    }
}

// ---------------------------------------------------------------------------
// 云盘主页设计稿（markd-cloud-drive.html）配色与自绘控件
// 浅色主题逐项取设计稿 CSS 变量色值；深色主题沿用同一结构做暗色映射。
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub(super) struct DrivePal {
    pub(super) bg: Color32,
    pub(super) surface: Color32,
    pub(super) surface_subtle: Color32,
    pub(super) border: Color32,
    pub(super) border_strong: Color32,
    pub(super) text: Color32,
    pub(super) secondary: Color32,
    pub(super) muted: Color32,
    pub(super) primary: Color32,
    pub(super) primary_hover: Color32,
    pub(super) primary_soft: Color32,
    pub(super) success: Color32,
    pub(super) success_soft: Color32,
    pub(super) danger: Color32,
    pub(super) danger_soft: Color32,
    pub(super) row_line: Color32,
    pub(super) row_hover: Color32,
    pub(super) topbar: Color32,
    pub(super) foot_bg: Color32,
    pub(super) seg_bg: Color32,
    pub(super) notice_start: Color32,
    pub(super) notice_end: Color32,
    pub(super) notice_border: Color32,
    pub(super) notice_text: Color32,
    pub(super) notice_link: Color32,
    pub(super) shadow: Color32,
}

impl DrivePal {
    pub(super) fn new(theme: &Theme) -> Self {
        if is_dark(theme) {
            Self {
                bg: Color32::from_rgb(17, 21, 31),
                surface: Color32::from_rgb(27, 33, 48),
                surface_subtle: Color32::from_rgb(32, 40, 58),
                border: Color32::from_rgb(44, 53, 72),
                border_strong: Color32::from_rgb(58, 70, 94),
                text: Color32::from_rgb(232, 238, 247),
                secondary: Color32::from_rgb(167, 180, 200),
                muted: Color32::from_rgb(117, 131, 154),
                primary: Color32::from_rgb(96, 165, 250),
                primary_hover: Color32::from_rgb(59, 130, 246),
                primary_soft: Color32::from_rgba_unmultiplied(59, 130, 246, 44),
                success: Color32::from_rgb(52, 211, 153),
                success_soft: Color32::from_rgba_unmultiplied(16, 185, 129, 36),
                danger: Color32::from_rgb(248, 113, 113),
                danger_soft: Color32::from_rgba_unmultiplied(248, 113, 113, 34),
                row_line: Color32::from_rgb(38, 46, 63),
                row_hover: Color32::from_rgb(35, 43, 60),
                topbar: Color32::from_rgba_unmultiplied(24, 30, 43, 235),
                foot_bg: Color32::from_rgb(24, 30, 43),
                seg_bg: Color32::from_rgb(38, 46, 63),
                notice_start: Color32::from_rgb(24, 50, 44),
                notice_end: Color32::from_rgb(27, 56, 48),
                notice_border: Color32::from_rgb(38, 88, 72),
                notice_text: Color32::from_rgb(134, 239, 203),
                notice_link: Color32::from_rgb(94, 227, 168),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 90),
            }
        } else {
            Self {
                bg: Color32::from_rgb(244, 246, 251),
                surface: Color32::WHITE,
                surface_subtle: Color32::from_rgb(248, 250, 252),
                border: Color32::from_rgb(230, 234, 242),
                border_strong: Color32::from_rgb(215, 222, 234),
                text: Color32::from_rgb(58, 70, 92),
                secondary: Color32::from_rgb(117, 129, 153),
                muted: Color32::from_rgb(161, 171, 192),
                primary: Color32::from_rgb(37, 99, 235),
                primary_hover: Color32::from_rgb(29, 78, 216),
                primary_soft: Color32::from_rgb(234, 241, 255),
                success: Color32::from_rgb(15, 157, 110),
                success_soft: Color32::from_rgb(230, 248, 241),
                danger: Color32::from_rgb(229, 72, 77),
                danger_soft: Color32::from_rgb(254, 240, 240),
                row_line: Color32::from_rgb(240, 242, 247),
                row_hover: Color32::from_rgb(247, 250, 255),
                topbar: Color32::from_rgba_unmultiplied(255, 255, 255, 217),
                foot_bg: Color32::from_rgb(251, 252, 254),
                seg_bg: Color32::from_rgb(238, 241, 247),
                notice_start: Color32::from_rgb(237, 250, 244),
                notice_end: Color32::from_rgb(244, 252, 248),
                notice_border: Color32::from_rgb(211, 240, 227),
                notice_text: Color32::from_rgb(23, 107, 82),
                notice_link: Color32::from_rgb(21, 122, 91),
                shadow: Color32::from_rgba_unmultiplied(24, 42, 84, 18),
            }
        }
    }
}

/// 多段线性渐变的取色（`stops` 按 t 升序，首尾覆盖 0..=1）。
pub(super) fn gradient_stops_color(stops: &[(f32, Color32)], t: f32) -> Color32 {
    if stops.is_empty() {
        return Color32::WHITE;
    }
    let t = t.clamp(0.0, 1.0);
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t <= t1 {
            let local = if (t1 - t0).abs() < f32::EPSILON {
                0.0
            } else {
                (t - t0) / (t1 - t0)
            };
            return mix(c0, c1, local);
        }
    }
    stops[stops.len() - 1].1
}

/// 圆角矩形渐变填充（按竖直或水平方向在多段色标间插值）。
pub(super) fn gradient_round_rect_stops(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    stops: &[(f32, Color32)],
    horizontal: bool,
) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 || stops.is_empty() {
        return;
    }
    let r = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let steps = 3usize;
    let mut pts: Vec<Pos2> = Vec::new();
    let corners = [
        (
            rect.right() - r,
            rect.top() + r,
            -std::f32::consts::FRAC_PI_2,
        ),
        (rect.right() - r, rect.bottom() - r, 0.0),
        (
            rect.left() + r,
            rect.bottom() - r,
            std::f32::consts::FRAC_PI_2,
        ),
        (rect.left() + r, rect.top() + r, std::f32::consts::PI),
    ];
    for (cx, cy, a0) in corners {
        for i in 0..=steps {
            let a = a0 + std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            pts.push(pos2(cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    let avg = gradient_stops_color(stops, 0.5);
    let mut mesh = egui::epaint::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.center(),
        uv: egui::epaint::WHITE_UV,
        color: avg,
    });
    for p in &pts {
        let t = if horizontal {
            (p.x - rect.left()) / rect.width()
        } else {
            (p.y - rect.top()) / rect.height()
        };
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *p,
            uv: egui::epaint::WHITE_UV,
            color: gradient_stops_color(stops, t),
        });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend([0, 1 + i, 1 + ((i + 1) % n)]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 双色圆角矩形渐变填充（常用快捷入口）。
pub(super) fn gradient_round_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    start: Color32,
    end: Color32,
    horizontal: bool,
) {
    gradient_round_rect_stops(
        painter,
        rect,
        radius,
        &[(0.0, start), (1.0, end)],
        horizontal,
    );
}

/// 轻描文本：egui 没有独立字重，用极小的错位重描模拟设计稿的 550/650 字重。
pub(super) fn paint_dtext(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
    strong: bool,
) {
    let font = FontId::proportional(size);
    painter.text(pos, align, text, font.clone(), color);
    if strong {
        painter.text(pos + vec2(0.35, 0.0), align, text, font, color);
    }
}

pub(super) fn dtext_galley(
    ui: &Ui,
    text: &str,
    size: f32,
    color: Color32,
    strong: bool,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat {
            font_id: FontId::proportional(size),
            color,
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: max_w.max(16.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let _ = strong;
    ui.painter().layout_job(job)
}

#[derive(Clone, Copy)]
pub(super) enum DIcon {
    Upload,
    Folder,
    Plus,
    Settings,
    Refresh,
    Search,
    List,
    Grid,
    History,
    Share,
    Download,
    Rename,
    Delete,
    Check,
    ArrowRight,
}

/// 按设计稿 SVG（viewBox 24）手绘的线性图标。
pub(super) fn paint_dicon(
    painter: &egui::Painter,
    rect: Rect,
    kind: DIcon,
    color: Color32,
    thickness: f32,
) {
    let s = rect.width().min(rect.height());
    let ox = rect.center().x - s * 0.5;
    let oy = rect.center().y - s * 0.5;
    let p = |x: f32, y: f32| pos2(ox + x / 24.0 * s, oy + y / 24.0 * s);
    // 传入的 thickness 按设计稿 viewBox(24) 的描边宽度，随图标尺寸缩放。
    let st = Stroke::new((thickness * s / 24.0).max(0.75), color);
    let line = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| p(*x, *y)).collect();
        for pt in &v {
            painter.circle_filled(*pt, st.width * 0.5, color);
        }
        painter.add(egui::Shape::line(v, st));
    };
    match kind {
        DIcon::Upload => {
            line(&[(12.0, 16.0), (12.0, 4.0)]);
            line(&[(7.0, 9.0), (12.0, 4.0), (17.0, 9.0)]);
            line(&[(4.0, 16.0), (4.0, 20.0), (20.0, 20.0), (20.0, 16.0)]);
        }
        DIcon::Folder => {
            line(&[
                (3.0, 7.0),
                (9.0, 7.0),
                (11.0, 9.0),
                (19.0, 9.0),
                (21.0, 11.0),
                (21.0, 19.0),
                (3.0, 19.0),
                (3.0, 7.0),
            ]);
        }
        DIcon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        DIcon::Settings => {
            painter.circle_stroke(p(12.0, 12.0), s * 0.13, st);
            painter.circle_stroke(p(12.0, 12.0), s * 0.28, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let inner = p(12.0 + a.cos() * 7.8, 12.0 + a.sin() * 7.8);
                let outer = p(12.0 + a.cos() * 9.8, 12.0 + a.sin() * 9.8);
                painter.line_segment([inner, outer], st);
            }
        }
        DIcon::Refresh => {
            paint_refresh_icon(painter, rect.center(), s * 0.375, 0.0, color);
        }
        DIcon::Search => {
            painter.circle_stroke(p(11.0, 11.0), s * (7.0 / 24.0), st);
            line(&[(16.0, 16.0), (20.0, 20.0)]);
        }
        DIcon::List => {
            for y in [6.0, 12.0, 18.0] {
                line(&[(8.0, y), (21.0, y)]);
                painter.circle_filled(p(3.5, y), (s / 24.0).max(0.8), color);
            }
        }
        DIcon::Grid => {
            for (x, y) in [(3.0, 3.0), (14.0, 3.0), (3.0, 14.0), (14.0, 14.0)] {
                let r = Rect::from_min_max(p(x, y), p(x + 7.0, y + 7.0));
                painter.rect_stroke(r, CornerRadius::same(2), st, StrokeKind::Inside);
            }
        }
        DIcon::Share => {
            line(&[(12.0, 5.0), (12.0, 14.0)]);
            line(&[(8.0, 9.0), (12.0, 5.0), (16.0, 9.0)]);
            line(&[(5.0, 14.0), (5.0, 19.0), (19.0, 19.0), (19.0, 14.0)]);
        }
        DIcon::History => {
            let c = p(12.0, 12.0);
            let rad = s * (9.0 / 24.0);
            let start = -std::f32::consts::FRAC_PI_2 + 0.7;
            let sweep = std::f32::consts::TAU * 0.84;
            let mut pts = Vec::new();
            for i in 0..=26 {
                let a = start + sweep * i as f32 / 26.0;
                pts.push(pos2(c.x + a.cos() * rad, c.y + a.sin() * rad));
            }
            painter.add(egui::Shape::line(pts, st));
            line(&[(3.0, 8.0), (3.0, 3.0), (8.0, 3.0)]);
            line(&[(12.0, 7.0), (12.0, 12.5), (15.3, 14.5)]);
        }
        DIcon::Download => {
            line(&[(12.0, 4.0), (12.0, 16.0)]);
            line(&[(8.0, 12.0), (12.0, 16.0), (16.0, 12.0)]);
            line(&[(4.0, 18.0), (4.0, 20.0), (20.0, 20.0), (20.0, 18.0)]);
        }
        DIcon::Rename => {
            line(&[(12.0, 20.0), (21.0, 20.0)]);
            line(&[
                (5.0, 19.0),
                (6.0, 15.0),
                (16.5, 4.5),
                (19.5, 7.5),
                (9.0, 18.0),
                (5.0, 19.0),
            ]);
        }
        DIcon::Delete => {
            line(&[(3.0, 6.0), (21.0, 6.0)]);
            line(&[(8.0, 6.0), (8.0, 4.0), (16.0, 4.0), (16.0, 6.0)]);
            line(&[(5.0, 6.0), (6.0, 20.0), (18.0, 20.0), (19.0, 6.0)]);
            line(&[(10.0, 11.0), (10.0, 17.0)]);
            line(&[(14.0, 11.0), (14.0, 17.0)]);
        }
        DIcon::Check => {
            line(&[(20.0, 6.0), (9.0, 17.0), (4.0, 12.0)]);
        }
        DIcon::ArrowRight => {
            line(&[(5.0, 12.0), (19.0, 12.0)]);
            line(&[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)]);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DBtnKind {
    Primary,
    Default,
    Icon,
    Sm,
    SmPrimary,
    SmDanger,
}

/// 设计稿按钮（30px 默认 / 26px 小号 / 30px 图标，圆角 8，字号 12）。
pub(super) fn drive_button(
    ui: &mut Ui,
    pal: &DrivePal,
    label: &str,
    icon: Option<DIcon>,
    kind: DBtnKind,
    width: Option<f32>,
) -> Response {
    let enabled = ui.is_enabled();
    let small = matches!(
        kind,
        DBtnKind::Sm | DBtnKind::SmPrimary | DBtnKind::SmDanger
    );
    let height = if small { 26.0 } else { 30.0 };
    let font_size = if small { 11.5 } else { 12.0 };
    let icon_size = if small { 12.0 } else { 13.0 };
    let pad_x = if kind == DBtnKind::Icon
        || kind == DBtnKind::Primary
        || kind == DBtnKind::Default
        || kind == DBtnKind::SmPrimary
    {
        if small || kind == DBtnKind::SmPrimary {
            8.0
        } else {
            10.0
        }
    } else if kind == DBtnKind::SmDanger {
        8.0
    } else {
        6.0
    };
    let show_text = kind != DBtnKind::Icon && !label.is_empty();
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(font_size),
        Color32::PLACEHOLDER,
    );
    let has_icon = icon.is_some();
    let gap = if has_icon && show_text { 5.0 } else { 0.0 };
    let text_w = if show_text { galley.size().x } else { 0.0 };
    let icon_w = if has_icon { icon_size } else { 0.0 };
    let natural_w = if kind == DBtnKind::Icon {
        30.0
    } else if kind == DBtnKind::Sm || kind == DBtnKind::SmDanger {
        (text_w + icon_w + gap + 16.0).max(height)
    } else {
        (text_w + icon_w + gap + pad_x * 2.0).max(height)
    };
    let w = width
        .unwrap_or(natural_w)
        .max(if kind == DBtnKind::Icon { 30.0 } else { 24.0 });
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        let radius = CornerRadius::same(if small { 7 } else { 8 });
        if matches!(kind, DBtnKind::Default | DBtnKind::Icon) {
            // 设计稿 .btn 的极轻投影（shadow-sm）
            painter.rect_filled(
                rect.translate(vec2(0.0, 1.0)),
                radius,
                Color32::from_rgba_unmultiplied(20, 35, 70, 10),
            );
        }
        let (fg, border, fill): (Color32, Option<Color32>, Option<(Color32, Color32)>) = match kind
        {
            DBtnKind::Primary | DBtnKind::SmPrimary => {
                let (a, b) = if down {
                    (
                        mix(pal.primary_hover, Color32::BLACK, 0.08),
                        pal.primary_hover,
                    )
                } else if hovered {
                    (pal.primary, pal.primary_hover)
                } else {
                    (
                        Color32::from_rgb(47, 111, 246),
                        Color32::from_rgb(34, 88, 228),
                    )
                };
                (Color32::WHITE, None, Some((a, b)))
            }
            DBtnKind::Default => {
                let bg = if down {
                    Color32::from_rgb(245, 247, 252)
                } else if hovered {
                    Color32::from_rgb(251, 252, 255)
                } else {
                    pal.surface
                };
                let bd = if hovered {
                    Color32::from_rgb(185, 198, 220)
                } else {
                    pal.border_strong
                };
                (pal.text, Some(bd), Some((bg, bg)))
            }
            DBtnKind::Icon => {
                let bg = if down {
                    Color32::from_rgb(245, 247, 252)
                } else if hovered {
                    Color32::from_rgb(251, 252, 255)
                } else {
                    pal.surface
                };
                let bd = if hovered {
                    Color32::from_rgb(185, 198, 220)
                } else {
                    pal.border_strong
                };
                (pal.text, Some(bd), Some((bg, bg)))
            }
            DBtnKind::Sm | DBtnKind::SmDanger => {
                let (bg, fg) = if hovered || down {
                    if kind == DBtnKind::SmDanger {
                        (pal.danger_soft, pal.danger)
                    } else {
                        (pal.primary_soft, pal.primary)
                    }
                } else {
                    (Color32::TRANSPARENT, pal.secondary)
                };
                (
                    fg,
                    None,
                    if bg == Color32::TRANSPARENT {
                        None
                    } else {
                        Some((bg, bg))
                    },
                )
            }
        };
        if let Some((a, b)) = fill {
            if a == b {
                painter.rect_filled(rect, radius, a);
            } else {
                gradient_round_rect(&painter, rect, radius.nw as f32, a, b, false);
            }
        }
        if let Some(bd) = border {
            painter.rect_stroke(rect, radius, Stroke::new(1.0, bd), StrokeKind::Inside);
        }
        if kind == DBtnKind::Primary || kind == DBtnKind::SmPrimary {
            // 主按钮底部柔蓝投影
            let sh = Rect::from_min_max(
                pos2(rect.left() + 4.0, rect.bottom() - 1.0),
                pos2(rect.right() - 4.0, rect.bottom() + 4.0),
            );
            painter.rect_filled(
                sh,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(37, 99, 235, 36),
            );
        }
        let content_w = text_w + icon_w + gap;
        let start_x = rect.center().x - content_w * 0.5;
        if let Some(ic) = icon {
            let ir = Rect::from_center_size(
                pos2(start_x + icon_size * 0.5, rect.center().y),
                vec2(icon_size, icon_size),
            );
            paint_dicon(&painter, ir, ic, fg, 1.9);
        }
        if show_text {
            let tx = start_x + icon_w + gap;
            painter.galley(
                pos2(tx, rect.center().y - galley.size().y * 0.5),
                galley,
                fg,
            );
        }
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 设计稿 Markdown 紫色渐变「M↓」标记（viewBox 32）。
pub(super) fn paint_md_mark(painter: &egui::Painter, rect: Rect) {
    let s = rect.width().min(rect.height());
    let ox = rect.center().x - s * 0.5;
    let oy = rect.center().y - s * 0.5;
    let p = |x: f32, y: f32| pos2(ox + x / 32.0 * s, oy + y / 32.0 * s);

    // 白色圆角纸张底（rect x=2 y=2 w=28 h=28 rx=8.5）。
    let paper = Rect::from_min_max(p(2.0, 2.0), p(30.0, 30.0));
    // 淡紫投影：drop-shadow(0 1px 2px rgba(71,60,207,.14))
    painter.rect_filled(
        paper.translate(vec2(0.0, s * 0.045)).expand(s * 0.015),
        CornerRadius::same((8.5 / 32.0 * s).round() as u8),
        Color32::from_rgba_unmultiplied(71, 60, 207, 26),
    );
    painter.rect_filled(
        paper,
        CornerRadius::same((8.5 / 32.0 * s).round() as u8),
        Color32::WHITE,
    );

    let stops = [
        (0.00, Color32::from_rgb(71, 60, 207)),
        (0.26, Color32::from_rgb(109, 59, 228)),
        (0.50, Color32::from_rgb(143, 70, 241)),
        (0.74, Color32::from_rgb(176, 83, 246)),
        (1.00, Color32::from_rgb(224, 70, 239)),
    ];
    let stroke_w = (2.8 / 32.0 * s).max(1.2);
    let push_quad = |pts: &mut Vec<Pos2>, ctrl: Pos2, end: Pos2, steps: usize| {
        let start = *pts.last().unwrap_or(&ctrl);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            pts.push(pos2(
                u * u * start.x + 2.0 * u * t * ctrl.x + t * t * end.x,
                u * u * start.y + 2.0 * u * t * ctrl.y + t * t * end.y,
            ));
        }
    };
    let mut strokes: Vec<Vec<Pos2>> = Vec::new();

    // M 形主体：M6.5 20.5 V12.25 Q6.5 11.5 6.97 12.08 L10.34 16.19
    // Q11 17 11.66 16.19 L15.03 12.08 Q15.5 11.5 15.5 12.25 V20.5
    let mut m = vec![p(6.5, 20.5), p(6.5, 12.25)];
    push_quad(&mut m, p(6.5, 11.5), p(6.97, 12.08), 3);
    m.push(p(10.34, 16.19));
    push_quad(&mut m, p(11.0, 17.0), p(11.66, 16.19), 4);
    m.push(p(15.03, 12.08));
    push_quad(&mut m, p(15.5, 11.5), p(15.5, 12.25), 3);
    m.push(p(15.5, 20.5));
    strokes.push(m);

    // 箭头 V：M19.8 17.5 L22.47 20.17 Q23 20.7 23.53 20.17 L26.2 17.5
    let mut v = vec![p(19.8, 17.5), p(22.47, 20.17)];
    push_quad(&mut v, p(23.0, 20.7), p(23.53, 20.17), 3);
    v.push(p(26.2, 17.5));
    strokes.push(v);

    // 箭头竖线：M23 11.5 V19.8
    strokes.push(vec![p(23.0, 11.5), p(23.0, 19.8)]);

    let color_at = |pt: Pos2| {
        let x32 = (pt.x - ox) / s * 32.0;
        let t = ((x32 - 6.5) / (26.2 - 6.5)).clamp(0.0, 1.0);
        gradient_stops_color(&stops, t)
    };
    for pts in strokes {
        for pair in pts.windows(2) {
            let a = pair[0];
            let b = pair[1];
            let col = color_at(pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5));
            painter.line_segment([a, b], Stroke::new(stroke_w, col));
            painter.circle_filled(a, stroke_w * 0.5, col);
            painter.circle_filled(b, stroke_w * 0.5, col);
        }
    }
}

/// 文件行 / 网格卡片使用的小文件图标：设计稿实心蓝文件夹 / 白底紫渐变「M↓」。
pub(super) fn paint_drive_file_icon(
    painter: &egui::Painter,
    rect: Rect,
    pal: &DrivePal,
    is_dir: bool,
    name: &str,
) {
    let s = rect.width().min(rect.height());
    if is_dir {
        // 设计稿 folder-icon（viewBox 32）：M4 7H12V9.5H26A2 2 0 0 1 28 11.5V23A2 2 0 0 1 26 25H6A2 2 0 0 1 4 23Z
        let p = |x: f32, y: f32| pos2(rect.left() + x / 32.0 * s, rect.top() + y / 32.0 * s);
        let blue = Color32::from_rgb(24, 106, 255);
        let shadow = Color32::from_rgba_unmultiplied(24, 106, 255, 56);
        let body = || Rect::from_min_max(p(4.0, 9.5), p(28.0, 25.0));
        let tab = || Rect::from_min_max(p(4.0, 7.0), p(13.0, 11.5));
        let body_r = (2.0 / 32.0 * s).round() as u8;
        // 轻投影
        painter.rect_filled(
            body().translate(vec2(0.0, s * 0.055)),
            CornerRadius::same(body_r),
            shadow,
        );
        painter.rect_filled(
            tab().translate(vec2(0.0, s * 0.055)),
            CornerRadius::same(body_r),
            shadow,
        );
        painter.rect_filled(tab(), CornerRadius::same(body_r), blue);
        painter.rect_filled(body(), CornerRadius::same(body_r), blue);
        // 文件夹上沿与小标签之间的切口（保持整体实心色块）
        painter.rect_filled(
            Rect::from_min_max(p(12.0, 9.5), p(28.0, 25.0)),
            CornerRadius::same(body_r),
            blue,
        );
    } else if name.to_ascii_lowercase().ends_with(".md")
        || name.to_ascii_lowercase().ends_with(".markdown")
    {
        paint_md_mark(painter, rect);
    } else {
        // 自定义云盘可上传任意格式：用中性浅蓝灰文件图标兜底
        let radius = (rect.width() * 0.264).round() as u8;
        gradient_round_rect(
            painter,
            rect,
            radius as f32,
            Color32::from_rgb(241, 245, 251),
            Color32::from_rgb(226, 233, 244),
            false,
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(1.0, pal.border),
            StrokeKind::Inside,
        );
        let c = rect.center();
        let w = s * 0.34;
        let h = s * 0.42;
        let doc = Rect::from_center_size(c, vec2(w, h));
        painter.rect_stroke(
            doc,
            CornerRadius::same(2),
            Stroke::new((s * 0.05).max(1.2), pal.secondary),
            StrokeKind::Inside,
        );
    }
}

pub(super) fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / KB / KB)
    } else {
        format!("{:.2} GB", b / KB / KB / KB)
    }
}

pub(super) fn fmt_time(ms: i64) -> String {
    use chrono::TimeZone;
    if ms <= 0 {
        return "—".to_string();
    }
    let dt = chrono::Local.timestamp_millis_opt(ms).single();
    match dt {
        Some(d) => d.format("%Y-%m-%d %H:%M").to_string(),
        None => "—".to_string(),
    }
}

/// 单行省略文本布局（超宽以 … 结尾，不换行）。
pub(super) fn ellipsis_galley(
    ui: &Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat {
            font_id: FontId::proportional(size),
            color,
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: max_w.max(24.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

// ---------------------------------------------------------------------------
// 自绘按钮 / 输入框
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BtnStyle {
    /// 主操作：主题强调色实底。
    Primary,
    /// 次操作：描边 + 页面底色。
    Secondary,
    /// 确认删除的浅红底按钮。
    DangerSoft,
}

/// 统一的自绘按钮：返回 Response（已带手型光标）。
pub(super) fn btn(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    icon: Option<&str>,
    label: &str,
    style: BtnStyle,
    height: f32,
) -> Response {
    btn_impl(ui, theme, icons, icon, label, style, height, None)
}

pub(super) fn btn_impl(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    icon: Option<&str>,
    label: &str,
    style: BtnStyle,
    height: f32,
    fixed_width: Option<f32>,
) -> Response {
    let enabled = ui.is_enabled();
    let small = height <= 28.0;
    let font = FontId::proportional(if small { 12.5 } else { 13.5 });
    let pad_x = if small { 8.0 } else { 14.0 };
    let icon_w = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() { 5.0 } else { 0.0 };
    // 用占位色排版：真正颜色由后面 `painter.galley(..., fg)` 的 fallback 决定，
    // 否则写死白色会让浅色主题下次按钮（描边款）的白字融进白底看不见。
    let text_galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER);
    let natural_w = (text_galley.size().x + pad_x * 2.0 + icon_w + gap).max(height);
    let w = fixed_width.map(|fw| fw.max(height)).unwrap_or(natural_w);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();

    let (fill, stroke, fg) = match style {
        BtnStyle::Primary => {
            let base = if down {
                mix(theme.accent, Color32::BLACK, 0.14)
            } else if hovered {
                mix(theme.accent, Color32::WHITE, 0.16)
            } else {
                theme.accent
            };
            (base, Stroke::NONE, Color32::WHITE)
        }
        BtnStyle::Secondary => {
            let base = if down {
                mix(surface(theme), theme.text, 0.14)
            } else if hovered {
                mix(surface(theme), theme.text, 0.07)
            } else {
                surface(theme)
            };
            (base, Stroke::new(1.0, theme.border), theme.text)
        }
        BtnStyle::DangerSoft => {
            let base = alpha(RED, if hovered { 44 } else { 28 });
            (base, Stroke::NONE, RED)
        }
    };
    let (fill, fg) = if enabled {
        (fill, fg)
    } else {
        (fill.gamma_multiply(0.6), fg.gamma_multiply(0.45))
    };

    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(if small { 6 } else { 8 });
        let painter = ui.painter().clone();
        if fill.a() > 0 {
            painter.rect_filled(rect, radius, fill);
        }
        if stroke != Stroke::NONE {
            let s = if enabled {
                stroke
            } else {
                Stroke::new(stroke.width, stroke.color.gamma_multiply(0.5))
            };
            painter.rect_stroke(rect, radius, s, StrokeKind::Inside);
        }
        let content_w = text_galley.size().x + icon_w + gap;
        let start_x = rect.center().x - content_w * 0.5;
        if let Some(key) = icon {
            let icon_rect = Rect::from_center_size(
                pos2(start_x + icon_w * 0.5, rect.center().y),
                vec2(14.0, 14.0),
            );
            icons.paint_ui(ui, icon_rect, key, 14.0, fg);
        }
        painter.galley(
            pos2(
                start_x + icon_w + gap,
                rect.center().y - text_galley.size().y * 0.5,
            ),
            text_galley,
            fg,
        );
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 自绘刷新图标：一段约 280° 的圆弧 + 顺时针箭头，`rotation` 控制旋转角度。
pub(super) fn paint_refresh_icon(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    rotation: f32,
    color: Color32,
) {
    let stroke = Stroke::new((radius * 0.22).max(0.8), color);
    let start = -std::f32::consts::FRAC_PI_2 + rotation;
    let sweep = std::f32::consts::TAU * 0.78;
    let steps = 30usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start + sweep * i as f32 / steps as f32;
        pts.push(pos2(
            center.x + a.cos() * radius,
            center.y + a.sin() * radius,
        ));
    }
    let end = *pts.last().unwrap();
    let a = start + sweep;
    let tangent = vec2(-a.sin(), a.cos());
    let normal = vec2(-tangent.y, tangent.x);
    let tip = end + tangent * radius * 0.18;
    let base = end - tangent * radius * 0.5;
    painter.line_segment([tip, base + normal * radius * 0.42], stroke);
    painter.line_segment([tip, base - normal * radius * 0.42], stroke);
    painter.add(egui::Shape::line(pts, stroke));
}

/// 面包屑里的可点击文字（当前项不可点，颜色加重）。
pub(super) fn crumb(ui: &mut Ui, theme: &Theme, label: &str, current: bool) -> Response {
    let font = FontId::proportional(13.5);
    let color = if current { theme.text } else { theme.accent };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(galley.size().x + 16.0, 26.0),
        if current {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    if !current && resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            alpha(theme.accent, if is_dark(theme) { 40 } else { 22 }),
        );
    }
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    if current {
        resp
    } else {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    }
}

pub(super) fn chevron(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 26.0), Sense::hover());
    let c = rect.center();
    let stroke = Stroke::new(1.3, theme.dim.gamma_multiply(0.8));
    ui.painter()
        .line_segment([pos2(c.x - 2.2, c.y - 4.2), pos2(c.x + 2.2, c.y)], stroke);
    ui.painter()
        .line_segment([pos2(c.x + 2.2, c.y), pos2(c.x - 2.2, c.y + 4.2)], stroke);
}

/// 圆角提示条（错误 / 警告）。
pub(super) fn banner(
    ui: &mut Ui,
    theme: &Theme,
    color: Color32,
    text: &str,
    dismiss: Option<&mut bool>,
) {
    let fill = alpha(color, if is_dark(theme) { 38 } else { 20 });
    let stroke = alpha(color, if is_dark(theme) { 110 } else { 70 });
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.horizontal(|ui| {
                // 左侧小圆点
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.5, color);
                ui.add_space(2.0);
                let fg = if is_dark(theme) {
                    mix(color, Color32::WHITE, 0.45)
                } else {
                    color
                };
                ui.add(egui::Label::new(RichText::new(text).size(13.0).color(fg)).wrap());
                if let Some(flag) = dismiss {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Label::new(RichText::new("×").size(15.0).color(fg))
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            *flag = true;
                        }
                    });
                }
            });
        });
}

// ---------------------------------------------------------------------------
// 页面入口
// ---------------------------------------------------------------------------
