//! 云盘主页视觉基础：调色板、自绘图标、按钮与绘制辅助。

use super::*;

pub(super) const GREEN: Color32 = Color32::from_rgb(16, 153, 102);
pub(super) const RED: Color32 = Color32::from_rgb(224, 79, 95);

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
    pub(super) surface_3: Color32,
    pub(super) border: Color32,
    pub(super) border_strong: Color32,
    pub(super) text: Color32,
    pub(super) secondary: Color32,
    pub(super) muted: Color32,
    pub(super) primary: Color32,
    pub(super) primary_hover: Color32,
    pub(super) primary_soft: Color32,
    pub(super) violet: Color32,
    pub(super) violet_soft: Color32,
    pub(super) success: Color32,
    pub(super) success_soft: Color32,
    pub(super) amber: Color32,
    pub(super) amber_soft: Color32,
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
    /// 逐项取设计稿 markd-cloud-drive.html 的 CSS 变量色值；深色主题沿用同一结构做暗色映射。
    pub(super) fn new(theme: &Theme) -> Self {
        if is_dark(theme) {
            Self {
                bg: Color32::from_rgb(15, 19, 29),
                surface: Color32::from_rgb(25, 31, 46),
                surface_subtle: Color32::from_rgb(30, 38, 55),
                surface_3: Color32::from_rgb(38, 47, 67),
                border: Color32::from_rgb(43, 52, 72),
                border_strong: Color32::from_rgb(58, 70, 96),
                text: Color32::from_rgb(232, 238, 248),
                secondary: Color32::from_rgb(168, 180, 201),
                muted: Color32::from_rgb(116, 130, 156),
                primary: Color32::from_rgb(104, 140, 255),
                primary_hover: Color32::from_rgb(84, 120, 240),
                primary_soft: Color32::from_rgba_unmultiplied(64, 102, 255, 46),
                violet: Color32::from_rgb(152, 128, 255),
                violet_soft: Color32::from_rgba_unmultiplied(118, 87, 245, 40),
                success: Color32::from_rgb(45, 196, 139),
                success_soft: Color32::from_rgba_unmultiplied(16, 153, 102, 40),
                amber: Color32::from_rgb(236, 162, 62),
                amber_soft: Color32::from_rgba_unmultiplied(217, 130, 11, 40),
                danger: Color32::from_rgb(244, 104, 118),
                danger_soft: Color32::from_rgba_unmultiplied(224, 79, 95, 38),
                row_line: Color32::from_rgb(37, 45, 62),
                row_hover: Color32::from_rgb(33, 42, 60),
                topbar: Color32::from_rgb(24, 30, 45),
                foot_bg: Color32::from_rgb(22, 28, 42),
                seg_bg: Color32::from_rgb(38, 47, 67),
                notice_start: Color32::from_rgb(20, 52, 44),
                notice_end: Color32::from_rgb(24, 58, 49),
                notice_border: Color32::from_rgb(36, 92, 74),
                notice_text: Color32::from_rgb(120, 226, 184),
                notice_link: Color32::from_rgb(94, 227, 168),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 90),
            }
        } else {
            Self {
                bg: Color32::from_rgb(243, 245, 251),                 // --bg #f3f5fb
                surface: Color32::WHITE,                              // --surface #ffffff
                surface_subtle: Color32::from_rgb(248, 250, 255),     // --surface-2 #f8faff
                surface_3: Color32::from_rgb(241, 244, 252),          // --surface-3 #f1f4fc
                border: Color32::from_rgb(230, 234, 244),             // --border #e6eaf4
                border_strong: Color32::from_rgb(214, 221, 235),      // --border-strong #d6ddeb
                text: Color32::from_rgb(23, 32, 56),                  // --text #172038
                secondary: Color32::from_rgb(74, 85, 112),            // --text-2 #4a5570
                muted: Color32::from_rgb(135, 146, 171),              // --muted #8792ab
                primary: Color32::from_rgb(48, 85, 255),              // --primary #3055ff
                primary_hover: Color32::from_rgb(36, 69, 230),        // --primary-hover #2445e6
                primary_soft: Color32::from_rgb(237, 241, 255),       // --primary-soft #edf1ff
                violet: Color32::from_rgb(118, 87, 245),              // --violet #7657f5
                violet_soft: Color32::from_rgb(241, 237, 255),        // --violet-soft #f1edff
                success: Color32::from_rgb(16, 153, 102),             // --green #109966
                success_soft: Color32::from_rgb(231, 248, 240),       // --green-soft #e7f8f0
                amber: Color32::from_rgb(217, 130, 11),               // --amber #d9820b
                amber_soft: Color32::from_rgb(255, 245, 229),         // --amber-soft #fff5e5
                danger: Color32::from_rgb(224, 79, 95),               // --red #e04f5f
                danger_soft: Color32::from_rgb(255, 240, 242),        // --red-soft #fff0f2
                row_line: Color32::from_rgb(240, 243, 249),           // #f0f3f9
                row_hover: Color32::from_rgb(248, 250, 255),          // #f8faff
                topbar: Color32::from_rgb(249, 250, 255),             // 渐变底色近似
                foot_bg: Color32::from_rgb(252, 253, 255),
                seg_bg: Color32::from_rgb(241, 244, 252),             // --surface-3
                notice_start: Color32::from_rgb(231, 248, 240),       // --green-soft
                notice_end: Color32::from_rgb(231, 248, 240),
                notice_border: Color32::from_rgb(205, 238, 223),      // #cdeedf
                notice_text: Color32::from_rgb(12, 125, 85),          // #0c7d55
                notice_link: Color32::from_rgb(12, 125, 85),
                shadow: Color32::from_rgba_unmultiplied(31, 48, 96, 20),
            }
        }
    }

    pub(super) fn dark(&self) -> bool {
        self.text.r() > 180 && self.bg.r() < 80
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DIcon {
    Upload,
    FolderUp,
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
    Close,
    Back,
    Star,
    StarOn,
    Queue,
    Restore,
    Chevron,
    Up,
    Down,
}

/// 按设计稿 SVG（viewBox 24 / 12）手绘的线性图标。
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
            line(&[(8.0, 8.0), (12.0, 4.0), (16.0, 8.0)]);
            line(&[(4.0, 15.0), (4.0, 18.0), (6.0, 20.0), (18.0, 20.0), (20.0, 18.0), (20.0, 15.0)]);
        }
        DIcon::FolderUp => {
            line(&[(3.0, 7.0), (4.0, 5.0), (8.0, 5.0), (10.0, 7.0), (18.0, 7.0), (20.0, 9.0), (20.0, 18.0), (18.0, 20.0), (6.0, 20.0), (4.0, 18.0), (4.0, 7.0)]);
            line(&[(12.0, 16.0), (12.0, 11.0)]);
            line(&[(10.0, 13.0), (12.0, 11.0), (14.0, 13.0)]);
        }
        DIcon::Folder => {
            // 实心文件夹（设计稿 i-folder：fill=currentColor）
            let tab = Rect::from_min_max(p(3.0, 5.0), p(11.5, 9.5));
            let body = Rect::from_min_max(p(3.0, 7.5), p(21.0, 19.5));
            let r = (2.5 / 24.0 * s).max(1.0) as u8;
            painter.rect_filled(tab, CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, color);
            painter.rect_filled(body, CornerRadius::same(r), color);
        }
        DIcon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        DIcon::Settings => {
            painter.circle_stroke(p(12.0, 12.0), s * 0.125, st);
            // 齿轮轮廓：外圈 8 个齿
            let mut pts = Vec::new();
            for i in 0..=64 {
                let a = i as f32 * std::f32::consts::TAU / 64.0;
                let tooth = (a * 8.0).sin().max(0.0).powf(3.0);
                let rad = 7.2 + 2.2 * tooth;
                pts.push(p(12.0 + a.cos() * rad, 12.0 + a.sin() * rad));
            }
            painter.add(egui::Shape::line(pts, st));
        }
        DIcon::Refresh => {
            // 设计稿 i-sync：上下两段带箭头的同步弧线
            let c = p(12.0, 12.0);
            let rad = s * (8.0 / 24.0);
            let arc = |a0: f32, a1: f32| {
                let mut pts = Vec::new();
                for i in 0..=18 {
                    let a = a0 + (a1 - a0) * i as f32 / 18.0;
                    pts.push(pos2(c.x + a.cos() * rad, c.y + a.sin() * rad));
                }
                painter.add(egui::Shape::line(pts, st));
            };
            arc(0.15, std::f32::consts::FRAC_PI_2 + 0.35);
            arc(std::f32::consts::PI + 0.15, std::f32::consts::PI * 1.5 + 0.35);
            line(&[(4.0, 4.0), (4.0, 8.5), (8.5, 8.5)]);
            line(&[(20.0, 20.0), (20.0, 15.5), (15.5, 15.5)]);
        }
        DIcon::Search => {
            painter.circle_stroke(p(11.0, 11.0), s * (7.0 / 24.0), st);
            line(&[(16.2, 16.2), (20.0, 20.0)]);
        }
        DIcon::List => {
            for y in [6.0, 12.0, 18.0] {
                line(&[(8.0, y), (21.0, y)]);
                painter.circle_filled(p(3.5, y), (s * 0.055).max(1.0), color);
            }
        }
        DIcon::Grid => {
            for (x, y) in [(3.0, 3.0), (14.0, 3.0), (3.0, 14.0), (14.0, 14.0)] {
                let r = Rect::from_min_max(p(x, y), p(x + 7.0, y + 7.0));
                painter.rect_stroke(
                    r,
                    CornerRadius::same((1.5 / 24.0 * s).max(1.0) as u8),
                    st,
                    StrokeKind::Inside,
                );
            }
        }
        DIcon::Share => {
            painter.circle_stroke(p(6.0, 12.0), s * 0.13, st);
            painter.circle_stroke(p(18.0, 6.0), s * 0.13, st);
            painter.circle_stroke(p(18.0, 18.0), s * 0.13, st);
            line(&[(7.2, 11.3), (16.8, 6.7)]);
            line(&[(7.2, 12.7), (16.8, 17.3)]);
        }
        DIcon::History => {
            let c = p(12.0, 12.0);
            let rad = s * (9.0 / 24.0);
            let start = -std::f32::consts::FRAC_PI_2 - 0.75;
            let sweep = std::f32::consts::TAU * 0.84;
            let mut pts = Vec::new();
            for i in 0..=26 {
                let a = start + sweep * i as f32 / 26.0;
                pts.push(pos2(c.x + a.cos() * rad, c.y + a.sin() * rad));
            }
            painter.add(egui::Shape::line(pts, st));
            line(&[(3.0, 3.0), (3.0, 8.0), (8.0, 8.0)]);
            line(&[(12.0, 7.0), (12.0, 12.0), (15.2, 14.0)]);
        }
        DIcon::Download => {
            line(&[(12.0, 4.0), (12.0, 16.0)]);
            line(&[(8.0, 12.0), (12.0, 16.0), (16.0, 12.0)]);
            line(&[(4.0, 16.0), (4.0, 18.0), (6.0, 20.0), (18.0, 20.0), (20.0, 18.0), (20.0, 16.0)]);
        }
        DIcon::Rename => {
            line(&[(4.0, 20.0), (8.0, 20.0), (18.5, 9.5)]);
            line(&[(15.5, 6.5), (18.5, 9.5)]);
            painter.circle_filled(p(18.5, 9.5), st.width * 0.5, color);
        }
        DIcon::Delete => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(9.0, 7.0), (9.0, 5.0), (15.0, 5.0), (15.0, 7.0)]);
            line(&[(6.0, 7.0), (7.0, 19.0), (9.0, 21.0), (15.0, 21.0), (17.0, 19.0), (18.0, 7.0)]);
            line(&[(10.0, 11.0), (10.0, 17.0)]);
            line(&[(14.0, 11.0), (14.0, 17.0)]);
        }
        DIcon::Check => {
            line(&[(5.0, 12.0), (9.5, 16.5), (19.0, 7.0)]);
        }
        DIcon::ArrowRight => {
            line(&[(5.0, 12.0), (19.0, 12.0)]);
            line(&[(14.0, 7.0), (19.0, 12.0), (14.0, 17.0)]);
        }
        DIcon::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        DIcon::Back => {
            line(&[(19.0, 12.0), (5.0, 12.0)]);
            line(&[(10.0, 7.0), (5.0, 12.0), (10.0, 17.0)]);
        }
        DIcon::Star | DIcon::StarOn => {
            let pts: Vec<Pos2> = [
                (12.0, 3.0), (14.7, 8.6), (20.8, 9.5), (16.4, 13.8), (17.4, 19.9),
                (12.0, 17.1), (6.6, 19.9), (7.6, 13.8), (3.2, 9.5), (9.3, 8.6),
            ].iter().map(|(x, y)| p(*x, *y)).collect();
            if kind == DIcon::Star {
                let mut closed = pts.clone();
                closed.push(pts[0]);
                let vst = Stroke::new(st.width.max(1.0), color);
                painter.add(egui::Shape::line(closed, vst));
            } else {
                let center = p(12.0, 12.6);
                let mut mesh = egui::epaint::Mesh::default();
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: center,
                    uv: egui::epaint::WHITE_UV,
                    color,
                });
                for pt in &pts {
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: *pt,
                        uv: egui::epaint::WHITE_UV,
                        color,
                    });
                }
                let n = pts.len() as u32;
                for i in 0..n {
                    mesh.indices.extend([0, 1 + i, 1 + ((i + 1) % n)]);
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        DIcon::Queue => {
            line(&[(4.0, 6.0), (15.0, 6.0)]);
            line(&[(4.0, 12.0), (15.0, 12.0)]);
            line(&[(4.0, 18.0), (11.0, 18.0)]);
            line(&[(18.0, 10.0), (18.0, 18.0)]);
            line(&[(15.5, 15.5), (18.0, 18.0), (20.5, 15.5)]);
        }
        DIcon::Restore => {
            let c = p(12.0, 12.0);
            let rad = s * (9.0 / 24.0);
            let start = -std::f32::consts::FRAC_PI_2 - 0.6;
            let sweep = std::f32::consts::TAU * 0.82;
            let mut pts = Vec::new();
            for i in 0..=24 {
                let a = start + sweep * i as f32 / 24.0;
                pts.push(pos2(c.x + a.cos() * rad, c.y + a.sin() * rad));
            }
            painter.add(egui::Shape::line(pts, st));
            line(&[(3.0, 8.0), (3.0, 3.0), (8.0, 3.0)]);
        }
        DIcon::Chevron => {
            line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]);
        }
        DIcon::Up => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(6.0, 8.0), p(18.0, 8.0), p(12.0, 2.0)],
                color,
                Stroke::NONE,
            ));
        }
        DIcon::Down => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(6.0, 4.0), p(18.0, 4.0), p(12.0, 10.0)],
                color,
                Stroke::NONE,
            ));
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
    SmOutline,
}

/// 设计稿按钮（.btn）：命令栏 33px、小号 29px；主按钮蓝渐变 + 柔蓝投影，次按钮白底描边。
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
        DBtnKind::Sm | DBtnKind::SmPrimary | DBtnKind::SmDanger | DBtnKind::SmOutline | DBtnKind::Icon
    );
    let height = if small { 29.0 } else { 33.0 };
    let font_size = if small { 12.0 } else { 12.5 };
    let icon_size = if small { 13.0 } else { 14.0 };
    let show_text = kind != DBtnKind::Icon && !label.is_empty();
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(font_size),
        Color32::PLACEHOLDER,
    );
    let has_icon = icon.is_some();
    let gap = if has_icon && show_text { 6.0 } else { 0.0 };
    let text_w = if show_text { galley.size().x } else { 0.0 };
    let icon_w = if has_icon { icon_size } else { 0.0 };
    let pad_x = if small { 9.0 } else { 11.0 };
    let natural_w = if kind == DBtnKind::Icon {
        29.0
    } else {
        (text_w + icon_w + gap + pad_x * 2.0).max(height)
    };
    let w = width
        .unwrap_or(natural_w)
        .max(if kind == DBtnKind::Icon { 29.0 } else { 24.0 });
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
        let radius = CornerRadius::same(8);
        let mut fg = pal.secondary;
        let mut border: Option<Color32> = None;
        let mut fill: Option<(Color32, Color32, bool)> = None; // (top, bottom, horizontal)
        match kind {
            DBtnKind::Primary | DBtnKind::SmPrimary => {
                let (a, b) = if down {
                    (Color32::from_rgb(36, 69, 230), Color32::from_rgb(30, 62, 214))
                } else if hovered {
                    (Color32::from_rgb(76, 108, 255), Color32::from_rgb(36, 69, 230))
                } else {
                    (Color32::from_rgb(61, 96, 255), Color32::from_rgb(43, 78, 245))
                };
                // 底部柔蓝投影
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(rect.left() + 3.0, rect.bottom() - 1.0),
                        pos2(rect.right() - 3.0, rect.bottom() + 4.0),
                    ),
                    CornerRadius::same(7),
                    Color32::from_rgba_unmultiplied(48, 85, 255, if pal.dark() { 26 } else { 60 }),
                );
                fg = Color32::WHITE;
                border = Some(if hovered {
                    Color32::from_rgb(36, 69, 230)
                } else {
                    Color32::from_rgb(43, 78, 245)
                });
                fill = Some((a, b, false));
            }
            DBtnKind::Default | DBtnKind::SmOutline => {
                let bg = if down {
                    pal.surface_3
                } else if hovered {
                    pal.surface_subtle
                } else {
                    pal.surface
                };
                let bd = if hovered {
                    pal.border_strong
                } else {
                    pal.border
                };
                fg = if hovered { pal.text } else { pal.secondary };
                border = Some(bd);
                fill = Some((bg, bg, false));
                painter.rect_filled(
                    rect.translate(vec2(0.0, 1.0)),
                    radius,
                    Color32::from_rgba_unmultiplied(23, 32, 56, 8),
                );
            }
            DBtnKind::Icon => {
                let bg = if down {
                    pal.surface_3
                } else if hovered {
                    pal.surface_subtle
                } else {
                    pal.surface
                };
                let bd = if hovered { pal.border_strong } else { pal.border };
                fg = if hovered { pal.text } else { pal.secondary };
                border = Some(bd);
                fill = Some((bg, bg, false));
                painter.rect_filled(
                    rect.translate(vec2(0.0, 1.0)),
                    radius,
                    Color32::from_rgba_unmultiplied(23, 32, 56, 8),
                );
            }
            DBtnKind::Sm | DBtnKind::SmDanger => {
                if hovered || down {
                    let bg = if down {
                        if kind == DBtnKind::SmDanger {
                            alpha(pal.danger, 36)
                        } else {
                            alpha(pal.text, 22)
                        }
                    } else if kind == DBtnKind::SmDanger {
                        pal.danger_soft
                    } else {
                        pal.surface_3
                    };
                    fill = Some((bg, bg, false));
                    fg = if kind == DBtnKind::SmDanger {
                        pal.danger
                    } else {
                        pal.text
                    };
                } else {
                    fg = if kind == DBtnKind::SmDanger {
                        pal.danger
                    } else {
                        pal.secondary
                    };
                }
            }
        }
        if let Some((a, b, horizontal)) = fill {
            if a == b {
                painter.rect_filled(rect, radius, a);
            } else {
                gradient_round_rect(&painter, rect, 8.0, a, b, horizontal);
            }
        }
        if let Some(bd) = border {
            painter.rect_stroke(rect, radius, Stroke::new(1.0, bd), StrokeKind::Inside);
        }
        if kind == DBtnKind::Primary || kind == DBtnKind::SmPrimary {
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, border.unwrap_or(pal.primary_hover)),
                StrokeKind::Inside,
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
        if !enabled {
            painter.rect_filled(
                rect,
                radius,
                if pal.dark() {
                    Color32::from_rgba_unmultiplied(15, 19, 29, 90)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 120)
                },
            );
        }
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 设计稿 .check 复选框：15×15、圆角 4、选中蓝底白勾、半选横线。
pub(super) fn paint_checkbox(
    painter: &egui::Painter,
    rect: Rect,
    pal: &DrivePal,
    state: CheckState,
    hovered: bool,
) {
    let r = CornerRadius::same(4);
    let active = state != CheckState::Off;
    let fill = if active {
        pal.primary
    } else {
        let _ = hovered;
        pal.surface
    };
    painter.rect_filled(rect, r, fill);
    let border = if active || hovered {
        pal.primary
    } else if pal.dark() {
        pal.border_strong
    } else {
        Color32::from_rgb(201, 210, 228)
    };
    painter.rect_stroke(
        rect,
        r,
        Stroke::new(if active { 1.0 } else { 1.5 }, border),
        StrokeKind::Inside,
    );
    match state {
        CheckState::On => {
            paint_dicon(painter, rect.shrink(2.5), DIcon::Check, Color32::WHITE, 2.8);
        }
        CheckState::Indeterminate => {
            painter.rect_filled(
                Rect::from_center_size(rect.center(), vec2(7.0, 2.0)),
                CornerRadius::same(1),
                Color32::WHITE,
            );
        }
        CheckState::Off => {}
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CheckState {
    Off,
    On,
    Indeterminate,
}

/// 带顶部圆角的横向渐变顶栏（设计稿 .topbar：linear-gradient(100deg,...)）。
pub(super) fn paint_topbar_band(
    painter: &egui::Painter,
    rect: Rect,
    radius_top: f32,
    pal: &DrivePal,
) {
    let (c0, c1, c2) = if pal.dark() {
        (Color32::from_rgb(24, 30, 45), Color32::from_rgb(26, 33, 50), Color32::from_rgb(29, 33, 52))
    } else {
        (Color32::from_rgb(251, 252, 255), Color32::from_rgb(246, 248, 255), Color32::from_rgb(248, 246, 255))
    };
    let r = radius_top.min(rect.width() * 0.5).min(rect.height() * 0.5);
    // 顶部两角为圆角的轮廓
    let mut pts: Vec<Pos2> = Vec::new();
    let arc_steps = 6usize;
    // 左上角
    let tl = pos2(rect.left() + r, rect.top() + r);
    for i in 0..=arc_steps {
        let a = std::f32::consts::PI + std::f32::consts::FRAC_PI_2 * i as f32 / arc_steps as f32;
        pts.push(pos2(tl.x + a.cos() * r, tl.y + a.sin() * r));
    }
    // 右上角
    let tr = pos2(rect.right() - r, rect.top() + r);
    for i in 0..=arc_steps {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * i as f32 / arc_steps as f32;
        pts.push(pos2(tr.x + a.cos() * r, tr.y + a.sin() * r));
    }
    pts.push(pos2(rect.right(), rect.bottom()));
    pts.push(pos2(rect.left(), rect.bottom()));
    // 三角扇三角化
    let mut mesh = egui::epaint::Mesh::default();
    let color_at = |x: f32| {
        let t = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        if t < 0.6 {
            mix(c0, c1, t / 0.6)
        } else {
            mix(c1, c2, (t - 0.6) / 0.4)
        }
    };
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: color_at(center.x),
    });
    for p in &pts {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *p,
            uv: egui::epaint::WHITE_UV,
            color: color_at(p.x),
        });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend([0, 1 + i, 1 + ((i + 1) % n)]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 把一段文字里的搜索关键字高亮成黄色底（设计稿 .fname mark）。
pub(super) fn highlight_galley(
    ui: &Ui,
    text: &str,
    query: &str,
    size: f32,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    let q = query.trim();
    let lower = text.to_lowercase();
    let ql = q.to_lowercase();
    let mark_bg = Color32::from_rgb(255, 240, 168);
    let base = TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    let mut pos = 0usize;
    if !ql.is_empty() {
        while let Some(found) = lower[pos..].find(&ql) {
            let start = pos + found;
            let end = start + ql.len();
            if start > pos {
                job.append(&text[pos..start], 0.0, base.clone());
            }
            let end = end.min(text.len());
            while end > start && !text.is_char_boundary(end) {
                // 避免大小写折叠导致字节长度变化时切到字符中间
                break;
            }
            if text.is_char_boundary(start) && text.is_char_boundary(end) {
                job.append(
                    &text[start..end],
                    0.0,
                    TextFormat {
                        background: mark_bg,
                        ..base.clone()
                    },
                );
                pos = end;
            } else {
                break;
            }
            if pos >= text.len() {
                break;
            }
        }
    }
    if pos < text.len() {
        job.append(&text[pos..], 0.0, base);
    }
    job.wrap = TextWrapping {
        max_width: max_w.max(24.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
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

/// 设计稿 .ftype 文件类型图标：文件夹（浅蓝圆角底 + 蓝色文件夹）、
/// Markdown（白底紫渐变 M↓）、其他文档（浅蓝 / 灰底 + 文件轮廓）。
/// `rect` 为 26×26 的图标区域。
pub(super) fn paint_drive_file_icon(
    painter: &egui::Painter,
    rect: Rect,
    pal: &DrivePal,
    is_dir: bool,
    name: &str,
) {
    let lower = name.to_ascii_lowercase();
    let radius = CornerRadius::same((rect.width() * 0.269).round().clamp(0.0, 255.0) as u8);
    if is_dir {
        // .ftype.folder { background:#e6efff; color:#2c62f5 }；深色主题用强调色淡底。
        let bg = if pal.dark() {
            alpha(pal.primary, 46)
        } else {
            Color32::from_rgb(230, 239, 255)
        };
        let fg = if pal.dark() {
            pal.primary
        } else {
            Color32::from_rgb(44, 98, 245)
        };
        painter.rect_filled(rect, radius, bg);
        let ir = Rect::from_center_size(rect.center(), vec2(rect.height() * 0.577, rect.height() * 0.577));
        paint_dicon(painter, ir, DIcon::Folder, fg, 1.9);
    } else if lower.ends_with(".md") || lower.ends_with(".markdown") {
        paint_md_mark(painter, rect);
    } else {
        // .ftype.doc { background:#e8f3ff; color:#2b84e8 }；.ftype.other 走 surface-3 + muted
        let (bg, fg) = if pal.dark() {
            (pal.surface_3, pal.secondary)
        } else if lower.ends_with(".txt") || lower.ends_with(".pdf") || lower.ends_with(".doc")
            || lower.ends_with(".docx") || lower.ends_with(".xls") || lower.ends_with(".xlsx")
        {
            (Color32::from_rgb(232, 243, 255), Color32::from_rgb(43, 132, 232))
        } else {
            (Color32::from_rgb(241, 244, 252), pal.muted)
        };
        painter.rect_filled(rect, radius, bg);
        let ir = Rect::from_center_size(rect.center(), vec2(rect.height() * 0.577, rect.height() * 0.577));
        // 文档轮廓：左上圆角 + 右上折角 + 两条内容线
        let s = ir.width().min(ir.height());
        let ox = ir.left();
        let oy = ir.top();
        let p = |x: f32, y: f32| pos2(ox + x / 24.0 * s, oy + y / 24.0 * s);
        let st = Stroke::new((1.8 / 24.0 * s).max(0.9), fg);
        painter.add(egui::Shape::line(vec![p(14.0,3.0), p(7.0,3.0), p(5.0,5.0), p(5.0,19.0), p(7.0,21.0), p(17.0,21.0), p(19.0,19.0), p(19.0,8.0), p(14.0,3.0)], st));
        painter.line_segment([p(14.0,3.0), p(14.0,8.0)], st);
        painter.line_segment([p(14.0,8.0), p(19.0,8.0)], st);
        painter.line_segment([p(9.0,13.0), p(15.0,13.0)], st);
        painter.line_segment([p(9.0,17.0), p(13.0,17.0)], st);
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

/// 设计稿相对时间：刚刚 / 今天 HH:MM / 昨天 HH:MM / MM-DD HH:MM。
pub(super) fn fmt_time_rel(ms: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    if ms <= 0 {
        return "—".to_string();
    }
    let Some(dt) = Local.timestamp_millis_opt(ms).single() else {
        return "—".to_string();
    };
    let now = Local::now();
    let day = now.date_naive();
    let d = dt.date_naive();
    if d == day {
        if (now - dt).num_minutes().abs() < 1 {
            "刚刚".to_string()
        } else {
            dt.format("今天 %H:%M").to_string()
        }
    } else if Some(d) == day.pred_opt() {
        dt.format("昨天 %H:%M").to_string()
    } else if d.year() == now.year() {
        dt.format("%m-%d %H:%M").to_string()
    } else {
        dt.format("%Y-%m-%d %H:%M").to_string()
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
