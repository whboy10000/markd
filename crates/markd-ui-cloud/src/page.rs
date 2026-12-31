//! 首页「Markd 云盘」整页（设计文档 7.1）。
//!
//! 视觉语言与首页其它云文件页 / 设置页保持一致：自绘圆角按钮、彩色文件图标、
//! 卡片式列表与状态胶囊；单击文件 = 秒开（走 `CloudUiState::open_file`），不弹下载框。

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use markd_core_cloud::WorkspaceState;
use markd_core_cloud::model::{CloudFileMeta, OFFICIAL_PROVIDER_ID};
use markd_core_cloud::worker::UploadConflictPolicy;
use markd_core_theme::theme::Theme;
use markd_ui_icons::icons::IconCache;

use crate::state::{
    CloudScope, CloudUiState, DeleteDialog, DiffKind, DragEntry, ExportFormat,
    ItemMenuState, TagDialog, TransferMode, TransferTaskState, split_name_ext,
};

/// 页面里产生、需要主应用处理的动作。
#[derive(Clone, Debug)]
pub enum CloudPageAction {
    /// 打开设置窗口的「云盘」页（管理云盘提供方）。
    ManageProviders,
    /// 官方云盘「去登录」（主应用打开账号登录弹窗）。
    LoginOfficial,
    /// 云盘页打开了某个文件（主应用切换首页为编辑器）。
    None,
}

// ---------------------------------------------------------------------------
// 配色与基础绘制辅助
// ---------------------------------------------------------------------------

const GREEN: Color32 = Color32::from_rgb(22, 163, 74);
const RED: Color32 = Color32::from_rgb(209, 73, 73);

fn is_dark(theme: &Theme) -> bool {
    theme.kind.is_dark()
}

/// 上传文件时的文件选择框：官方云盘只允许挑 Markdown 文件；
/// 自定义云盘不加过滤，任意格式都能选（兼容数据备份等文件）。
fn pick_upload_files(state: &CloudUiState) -> Option<Vec<std::path::PathBuf>> {
    let dialog = rfd::FileDialog::new();
    let dialog = if state.is_official_active() {
        dialog.add_filter("Markdown", &["md", "markdown"])
    } else {
        dialog
    };
    dialog.pick_files()
}

/// 两个颜色按比例混合（t=0 → a，t=1 → b）。
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// 取颜色并指定透明度（叠在页面底色上形成浅色底）。
fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 页面内卡片 / 输入框的底色（比 bg 略沉一档，深浅主题都成立）。
fn surface(theme: &Theme) -> Color32 {
    if is_dark(theme) {
        theme.panel
    } else {
        Color32::WHITE
    }
}

/// 细分隔线颜色。
fn hairline(theme: &Theme) -> Color32 {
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
struct DrivePal {
    bg: Color32,
    surface: Color32,
    surface_subtle: Color32,
    border: Color32,
    border_strong: Color32,
    text: Color32,
    secondary: Color32,
    muted: Color32,
    primary: Color32,
    primary_hover: Color32,
    primary_soft: Color32,
    success: Color32,
    success_soft: Color32,
    danger: Color32,
    danger_soft: Color32,
    row_line: Color32,
    row_hover: Color32,
    topbar: Color32,
    foot_bg: Color32,
    seg_bg: Color32,
    notice_start: Color32,
    notice_end: Color32,
    notice_border: Color32,
    notice_text: Color32,
    notice_link: Color32,
    shadow: Color32,
}

impl DrivePal {
    fn new(theme: &Theme) -> Self {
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
fn gradient_stops_color(stops: &[(f32, Color32)], t: f32) -> Color32 {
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
fn gradient_round_rect_stops(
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
fn gradient_round_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    start: Color32,
    end: Color32,
    horizontal: bool,
) {
    gradient_round_rect_stops(painter, rect, radius, &[(0.0, start), (1.0, end)], horizontal);
}

/// 轻描文本：egui 没有独立字重，用极小的错位重描模拟设计稿的 550/650 字重。
fn paint_dtext(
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

fn dtext_galley(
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
enum DIcon {
    Upload,
    Folder,
    Plus,
    Settings,
    Refresh,
    Search,
    List,
    Grid,
    History,
    Download,
    Rename,
    Delete,
    Check,
    ArrowRight,
}

/// 按设计稿 SVG（viewBox 24）手绘的线性图标。
fn paint_dicon(painter: &egui::Painter, rect: Rect, kind: DIcon, color: Color32, thickness: f32) {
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
enum DBtnKind {
    Primary,
    Default,
    Icon,
    Sm,
    SmPrimary,
    SmDanger,
}

/// 设计稿按钮（30px 默认 / 26px 小号 / 30px 图标，圆角 8，字号 12）。
fn drive_button(
    ui: &mut Ui,
    pal: &DrivePal,
    label: &str,
    icon: Option<DIcon>,
    kind: DBtnKind,
    width: Option<f32>,
) -> Response {
    let enabled = ui.is_enabled();
    let small = matches!(kind, DBtnKind::Sm | DBtnKind::SmPrimary | DBtnKind::SmDanger);
    let height = if small { 26.0 } else { 30.0 };
    let font_size = if small { 11.5 } else { 12.0 };
    let icon_size = if small { 12.0 } else { 13.0 };
    let pad_x = if kind == DBtnKind::Icon || kind == DBtnKind::Primary || kind == DBtnKind::Default || kind == DBtnKind::SmPrimary {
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
fn paint_md_mark(painter: &egui::Painter, rect: Rect) {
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
fn paint_drive_file_icon(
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

fn human_size(bytes: u64) -> String {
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

fn fmt_time(ms: i64) -> String {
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
fn ellipsis_galley(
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
enum BtnStyle {
    /// 主操作：主题强调色实底。
    Primary,
    /// 次操作：描边 + 页面底色。
    Secondary,
    /// 确认删除的浅红底按钮。
    DangerSoft,
}

/// 统一的自绘按钮：返回 Response（已带手型光标）。
fn btn(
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

fn btn_impl(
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
fn paint_refresh_icon(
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
fn crumb(ui: &mut Ui, theme: &Theme, label: &str, current: bool) -> Response {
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

fn chevron(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 26.0), Sense::hover());
    let c = rect.center();
    let stroke = Stroke::new(1.3, theme.dim.gamma_multiply(0.8));
    ui.painter()
        .line_segment([pos2(c.x - 2.2, c.y - 4.2), pos2(c.x + 2.2, c.y)], stroke);
    ui.painter()
        .line_segment([pos2(c.x + 2.2, c.y), pos2(c.x - 2.2, c.y + 4.2)], stroke);
}

/// 圆角提示条（错误 / 警告）。
fn banner(ui: &mut Ui, theme: &Theme, color: Color32, text: &str, dismiss: Option<&mut bool>) {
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

/// 首页右侧的 Markd 云盘整页。
pub fn cloud_page(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) -> Vec<CloudPageAction> {
    let mut actions = Vec::new();
    let pal = DrivePal::new(theme);
    let page_w = ui.available_width().max(320.0);
    let page_h = ui.available_height().max(200.0);
    ui.set_width(page_w);

    // 页面底色：--bg + 顶部两团极淡的紫 / 蓝径向光晕（对应设计稿 body 背景）。
    let bg_rect = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(bg_rect.expand2(vec2(0.0, page_h)), 0.0, pal.bg);
    if !is_dark(theme) {
        ui.painter().circle_filled(
            pos2(bg_rect.left() + page_w * 0.12, bg_rect.top() - 40.0),
            360.0,
            Color32::from_rgba_unmultiplied(124, 92, 255, 14),
        );
        ui.painter().circle_filled(
            pos2(bg_rect.left() + page_w * 0.92, bg_rect.top() - 30.0),
            320.0,
            Color32::from_rgba_unmultiplied(37, 99, 235, 14),
        );
    }

    // 顶部通栏（设计稿 .topbar）。
    header_bar(ui, theme, icons, state, &mut actions);

    let narrow = page_w <= 760.0;
    let pad_x = if narrow { 14.0 } else { 20.0 };
    let side = ((page_w - 940.0) * 0.5).max(0.0) + pad_x;
    let inner_w = (page_w - side * 2.0).max(280.0);
    egui::Frame::new()
        .inner_margin(Margin {
            left: 0,
            right: 0,
            top: 18,
            bottom: 30,
        })
        .show(ui, |ui| {
            ui.set_width(page_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_space(side);
                ui.vertical(|ui| {
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            if state.is_read_only_view() {
                let primary_name = state.provider_label(state.primary_id());
                let mut msg = format!(
                    "当前查看的是备份云盘「{}」（只读镜像，自动接收主云盘的同步）；如需新增 / 上传 / 重命名 / 删除，请先切回主云盘「{}」",
                    state.active_name(),
                    primary_name
                );
                if let Some(e) = state.backup_error(state.active_id()) {
                    msg.push_str(&format!("。最近一次同步错误：{e}"));
                }
                let mut dismiss = false;
                banner(ui, theme, Color32::from_rgb(217, 119, 6), &msg, Some(&mut dismiss));
                ui.add_space(10.0);
            }

            if let Some(err) = state.last_error.clone() {
                let mut dismiss = false;
                banner(ui, theme, RED, &err, Some(&mut dismiss));
                if dismiss {
                    state.last_error = None;
                }
                ui.add_space(10.0);
            }
            if let Some(notice) = state.last_notice.clone() {
                if !notice.is_empty() && !notice.starts_with("已同步") {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        icons.paint_ui(ui, rect.shrink(2.0), "arch:clipboard-line", 13.0, GREEN);
                        ui.add_space(2.0);
                        ui.label(RichText::new(&notice).size(12.5).color(pal.secondary));
                    });
                    ui.add_space(10.0);
                }
            }

            // ---- 未登录（官方云盘）----
            if state.is_official_active() && state.official.is_none() {
                hero_card(
                    ui,
                    theme,
                    icons,
                    "登录 Markd 账号",
                    "登录后，文档可同步到云端并在多台设备间秒开。\n也可以先添加自己的云盘（NAS / 云服务器 / S3 兼容存储）。",
                    |ui, theme, icons| {
                        if btn(ui, theme, icons, Some("arch:cloud"), "立即登录 / 注册", BtnStyle::Primary, 34.0).clicked() {
                            actions.push(CloudPageAction::LoginOfficial);
                        }
                        if btn(ui, theme, icons, Some("arch:settings-3-line"), "管理云盘", BtnStyle::Secondary, 34.0)
                            .clicked()
                        {
                            actions.push(CloudPageAction::ManageProviders);
                        }
                    },
                );
                return;
            }

            // ---- 用户云目录尚未初始化 ----
            let ws = state.workspace.get(state.active_id()).cloned();
            let not_ready = matches!(ws, None | Some(WorkspaceState::NotInitialized))
                || (state.is_official_active() && ws.is_none());
            if not_ready && state.is_read_only_view() {
                // 备份云盘由后台在主云盘首次复制时自动初始化，这里只读等待，不允许改配置。
                hero_card(
                    ui,
                    theme,
                    icons,
                    "备份云盘正在等待镜像初始化",
                    "不需要手动初始化：当主云盘上传 / 新增文件时，Markd 会自动在备份云盘创建用户云目录并同步数据。",
                    |ui, theme, icons| {
                        if btn(ui, theme, icons, Some("arch:cloud"), "刷新状态", BtnStyle::Secondary, 34.0).clicked() {
                            state.refresh();
                        }
                    },
                );
                return;
            }
            if not_ready && !state.is_official_active() {
                let title = format!("「{}」还没有初始化用户云目录", state.active_name());
                let dir_hint = cloud_dir_hint(state);
                hero_card(
                    ui,
                    theme,
                    icons,
                    &title,
                    "初始化后会在你的云盘存储里创建专属目录（notes / assets / .markd），之后所有上传下载都在这里进行。",
                    |ui, theme, icons| {
                        let label = if state.initializing { "正在初始化…" } else { "初始化用户云目录" };
                        ui.add_enabled_ui(!state.initializing, |ui| {
                            if btn(ui, theme, icons, Some("arch:cloud"), label, BtnStyle::Primary, 34.0).clicked() {
                                state.init_workspace();
                            }
                        });
                    },
                );
                if !dir_hint.is_empty() {
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(format!("位置：{dir_hint}")).size(12.0).color(theme.dim));
                    });
                }
                return;
            }
            if let Some(WorkspaceState::OccupiedByOther { existing_account }) = &ws {
                banner(
                    ui,
                    theme,
                    RED,
                    &format!("这个云目录已被账号 {existing_account} 占用，请更换用户目录名后重新初始化。"),
                    None,
                );
                return;
            }

            state.ensure_folder_tree_loaded();
            let can_operate = !state.is_read_only_view();

            // 云盘页快捷键（焦点不在输入框时）：⌘/Ctrl+A 全选，Delete 批量删除，Esc 取消多选。
            if !ui.ctx().egui_wants_keyboard_input() {
                let (cmd, select_all, delete_pressed, esc) = ui.ctx().input(|i| {
                    (
                        i.modifiers.command || i.modifiers.ctrl,
                        (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::A),
                        i.key_pressed(egui::Key::Delete)
                            || ((i.modifiers.command || i.modifiers.ctrl)
                                && i.key_pressed(egui::Key::Backspace)),
                        i.key_pressed(egui::Key::Escape),
                    )
                });
                let _ = cmd;
                if esc && (!state.batch_selected.is_empty() || state.batch_delete_dialog.is_some()) {
                    state.clear_batch_selection();
                    state.batch_delete_dialog = None;
                }
                if select_all && state.cloud_scope != CloudScope::Trash {
                    for f in state.files.clone() {
                        state.batch_selected.insert(f.file_id);
                    }
                }
                if delete_pressed
                    && !state.batch_selected.is_empty()
                    && state.cloud_scope != CloudScope::Trash
                    && state.batch_delete_dialog.is_none()
                {
                    state.open_batch_delete_dialog();
                }
            }

            // 操作工具栏（上传文件 / 上传文件夹 / 新建文件夹 + 搜索 + 视图切换）
            drive_toolbar(ui, &pal, state, can_operate);
            ui.add_space(10.0);
            drive_scope_bar(ui, &pal, state);

            // 同步提示条
            drive_sync_notice(ui, &pal, state);
            ui.add_space(14.0);

            // 子目录面包屑（根目录不显示，对应设计稿根目录布局）
            if !state.cwd.is_empty() {
                path_bar(ui, theme, state);
                ui.add_space(8.0);
            }

            if state.cloud_scope == CloudScope::Trash {
                drive_trash_area(ui, theme, &pal, state, can_operate);
            } else {
                drive_list_area(ui, theme, icons, &pal, state, can_operate);
            }
                });
            });
        });
    cloud_dialogs(ui.ctx(), theme, icons, state);
    cloud_enhancement_dialogs(ui.ctx(), theme, icons, state);
    if state.folder_panel_open {
        cloud_settings_window(ui.ctx(), theme, icons, state);
    }
    actions
}

/// 工具栏：左侧三枚操作按钮，右侧搜索框 + 列表 / 网格分段切换。
fn drive_toolbar(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState, can_operate: bool) {
    let full_w = ui.available_width();
    let not_ready_notice = state
        .is_read_only_notice()
        .unwrap_or("云盘尚未就绪，请先完成初始化");
    let narrow = full_w < 640.0;

    if narrow {
        drive_toolbar_left(ui, pal, state, can_operate, not_ready_notice);
        ui.add_space(9.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                drive_view_switcher(ui, pal, state);
                ui.add_space(7.0);
                drive_search_box(ui, pal, state);
            });
        });
    } else {
        ui.horizontal(|ui| {
            drive_toolbar_left(ui, pal, state, can_operate, not_ready_notice);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                drive_view_switcher(ui, pal, state);
                drive_search_box(ui, pal, state);
            });
        });
    }
}

fn drive_toolbar_left(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    not_ready_notice: &str,
) {
    ui.spacing_mut().item_spacing.x = 7.0;
    if drive_button(
        ui,
        pal,
        "上传文件",
        Some(DIcon::Upload),
        DBtnKind::Primary,
        None,
    )
    .clicked()
    {
        if !can_operate {
            state.last_notice = Some(not_ready_notice.to_string());
        } else if let Some(files) = pick_upload_files(state) {
            state.begin_upload_files(files);
        }
    }
    if drive_button(
        ui,
        pal,
        "上传文件夹",
        Some(DIcon::Folder),
        DBtnKind::Default,
        None,
    )
    .clicked()
    {
        if !can_operate {
            state.last_notice = Some(not_ready_notice.to_string());
        } else if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            state.begin_upload_dir(dir);
        }
    }
    if drive_button(
        ui,
        pal,
        "新建文件夹",
        Some(DIcon::Plus),
        DBtnKind::Default,
        None,
    )
    .clicked()
    {
        if !can_operate {
            state.last_notice = Some(not_ready_notice.to_string());
        } else {
            state.cloud_view_grid = false;
            state.inline.new_folder = Some("新建文件夹".to_string());
            state.inline.new_folder_fresh = true;
            state.inline.new_file = None;
        }
    }
    if state.uploading > 0 {
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("上传中 ×{}", state.uploading))
                .size(11.5)
                .color(pal.primary),
        );
    }
}

fn drive_view_switcher(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) {
    // 设计稿 .segmented：padding 2、每个按钮 26×24、gap 2。
    let (rect, _) = ui.allocate_exact_size(vec2(58.0, 28.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(8), pal.seg_bg);
    let btn_w = 26.0;
    let btn_h = 24.0;
    let y = rect.center().y - btn_h * 0.5;
    for (i, grid) in [false, true].into_iter().enumerate() {
        let x = rect.left() + 2.0 + i as f32 * (btn_w + 2.0);
        let br = Rect::from_min_size(pos2(x, y), vec2(btn_w, btn_h));
        let active = state.cloud_view_grid == grid;
        let id = ui.scope_id().with(("cloud_view_btn", i));
        let resp = ui.interact(br, id, Sense::click());
        if active {
            painter.rect_filled(
                br.translate(vec2(0.0, 1.0)),
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(20, 35, 70, 10),
            );
            painter.rect_filled(br, CornerRadius::same(6), pal.surface);
        } else if resp.hovered() {
            painter.rect_filled(
                br,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    if is_dark_like(pal) { 16 } else { 110 },
                ),
            );
        }
        let fg = if active { pal.primary } else { pal.secondary };
        let ir = Rect::from_center_size(br.center(), vec2(13.0, 13.0));
        paint_dicon(
            &painter,
            ir,
            if grid { DIcon::Grid } else { DIcon::List },
            fg,
            2.0,
        );
        if resp.clicked() && !active {
            state.cloud_view_grid = grid;
        }
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if grid { "网格视图" } else { "列表视图" });
    }
}

fn is_dark_like(pal: &DrivePal) -> bool {
    pal.text.r() > 180 && pal.bg.r() < 80
}

fn drive_search_box(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) -> Response {
    let search_id = ui.make_persistent_id("cloud_drive_search");
    let focused_now = ui.memory(|m| m.has_focus(search_id));
    let focus_t =
        ui.ctx()
            .animate_bool_with_time(search_id.with("focus_width"), focused_now, 0.20);
    let width = 165.0 + 25.0 * focus_t;
    let height = 30.0;
    let (rect, box_resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect.translate(vec2(0.0, 1.0)),
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(20, 35, 70, 10),
    );
    painter.rect_filled(rect, CornerRadius::same(8), pal.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, pal.border_strong),
        StrokeKind::Inside,
    );
    // 放大镜 13×13，距左 9px。
    let ir = Rect::from_center_size(
        pos2(rect.left() + 9.0 + 6.5, rect.center().y),
        vec2(13.0, 13.0),
    );
    paint_dicon(&painter, ir, DIcon::Search, pal.muted, 2.0);

    let inner = Rect::from_min_max(
        pos2(rect.left() + 28.0, rect.top() + 1.0),
        pos2(rect.right() - 10.0, rect.bottom() - 1.0),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.style_mut().visuals.weak_text_color = Some(pal.muted);
    child.style_mut().visuals.extreme_bg_color = Color32::TRANSPARENT;
    let resp = child.add(
        egui::TextEdit::singleline(&mut state.inline.search)
            .id(search_id)
            .frame(egui::Frame::NONE)
            .margin(Margin::same(0))
            .font(FontId::proportional(12.0))
            .text_color(pal.text)
            .hint_text(RichText::new("全盘搜索文件名 / 路径…").size(11.5).color(pal.muted))
            .min_size(vec2(inner.width(), inner.height()))
            .desired_width(f32::INFINITY)
            .align(Align2::LEFT_CENTER),
    );
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, Color32::from_rgb(122, 165, 255)),
            StrokeKind::Outside,
        );
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(10),
            Stroke::new(3.0, Color32::from_rgba_unmultiplied(37, 99, 235, 30)),
            StrokeKind::Outside,
        );
    }
    box_resp
}

fn drive_sync_notice(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) {
    let w = ui.available_width();
    // 设计稿 .sync-notice：padding 7px 11px，字号 11.5，圆角 9。
    let (rect, _) = ui.allocate_exact_size(vec2(w, 33.0), Sense::hover());
    let painter = ui.painter().clone();
    gradient_round_rect(&painter, rect, 9.0, pal.notice_start, pal.notice_end, true);
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, pal.notice_border),
        StrokeKind::Inside,
    );
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    let detail = if state.syncing || state.uploading > 0 {
        "正在同步…".to_string()
    } else if pending > 0 {
        format!("待同步：{pending} 项变更待处理")
    } else if let Some(n) = state.last_notice.as_ref() {
        if n.starts_with("已同步") {
            n.clone()
        } else {
            "已同步：所有文件均为最新".to_string()
        }
    } else {
        "已同步：所有文件均为最新".to_string()
    };
    let (head, rest) = if let Some(r) = detail.strip_prefix("已同步：") {
        ("已同步", Some(r.to_string()))
    } else if let Some(r) = detail.strip_prefix("已同步") {
        ("已同步", Some(r.trim_start_matches('：').to_string()))
    } else {
        (detail.as_str(), None)
    };
    let ic = Rect::from_center_size(
        pos2(rect.left() + 11.0 + 6.5, rect.center().y),
        vec2(13.0, 13.0),
    );
    paint_dicon(&painter, ic, DIcon::Check, pal.success, 2.0);
    let tx = rect.left() + 11.0 + 13.0 + 6.0;
    let g = painter.layout_no_wrap(
        head.to_string(),
        FontId::proportional(11.5),
        Color32::PLACEHOLDER,
    );
    let head_w = g.size().x;
    let head_y = rect.center().y - g.size().y * 0.5;
    painter.galley(pos2(tx, head_y), g, pal.notice_text);
    painter.galley(
        pos2(tx + 0.3, head_y),
        painter.layout_no_wrap(
            head.to_string(),
            FontId::proportional(11.5),
            pal.notice_text,
        ),
        pal.notice_text,
    );
    if let Some(rest) = rest {
        let txt = format!("：{rest}");
        paint_dtext(
            &painter,
            pos2(tx + head_w + 1.0, rect.center().y),
            Align2::LEFT_CENTER,
            &txt,
            11.5,
            pal.notice_text,
            false,
        );
    }
    // 右侧「查看同步详情 →」
    let link = "查看同步详情";
    let lg = painter.layout_no_wrap(
        link.to_string(),
        FontId::proportional(11.5),
        pal.notice_link,
    );
    let aw = 11.0;
    let link_w = lg.size().x + 3.0 + aw + 2.0;
    let link_rect = Rect::from_min_max(
        pos2(rect.right() - 11.0 - link_w, rect.top()),
        pos2(rect.right() - 11.0, rect.bottom()),
    );
    let lresp = ui.interact(
        link_rect,
        ui.scope_id().with("cloud_sync_notice_detail"),
        Sense::click(),
    );
    let lcolor = if lresp.hovered() {
        pal.notice_link.gamma_multiply(1.15)
    } else {
        pal.notice_link
    };
    let lg = painter.layout_no_wrap(link.to_string(), FontId::proportional(11.5), lcolor);
    painter.galley(
        pos2(link_rect.left(), rect.center().y - lg.size().y * 0.5),
        lg.clone(),
        lcolor,
    );
    let ar = Rect::from_center_size(
        pos2(link_rect.left() + lg.size().x + 3.0 + aw * 0.5, rect.center().y),
        vec2(aw, aw),
    );
    paint_dicon(&painter, ar, DIcon::ArrowRight, lcolor, 2.0);
    if lresp.hovered() {
        painter.line_segment(
            [
                pos2(link_rect.left(), rect.center().y + 8.0),
                pos2(
                    link_rect.left() + link_rect.width(),
                    rect.center().y + 8.0,
                ),
            ],
            Stroke::new(1.0, lcolor),
        );
    }
    if lresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        // 打开「云功能设置」查看本次同步与自动同步状态
        state.folder_panel_open = true;
        state.folder_refresh();
    }
}

/// 居中大卡片（未登录 / 未初始化引导）。
fn hero_card(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    title: &str,
    desc: &str,
    buttons: impl FnOnce(&mut Ui, &Theme, &mut IconCache),
) {
    let avail_w = ui.available_width();
    let card_w = (avail_w - 32.0).clamp(380.0, 520.0);
    let pad = ((avail_w - card_w) * 0.5).max(0.0);
    ui.add_space(36.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        egui::Frame::new()
            .fill(surface(theme))
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(16.0)
            .inner_margin(Margin {
                left: 28,
                right: 28,
                top: 28,
                bottom: 26,
            })
            .show(ui, |ui| {
                ui.set_width(card_w - 56.0);
                ui.vertical_centered(|ui| {
                    let (chip, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                    ui.painter().rect_filled(
                        chip,
                        CornerRadius::same(14),
                        alpha(theme.accent, if is_dark(theme) { 46 } else { 24 }),
                    );
                    icons.paint_ui(ui, chip.shrink(14.0), "arch:cloud", 24.0, theme.accent);
                    ui.add_space(12.0);
                    ui.label(RichText::new(title).size(18.0).strong().color(theme.text));
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(RichText::new(desc).size(13.0).color(theme.dim)).wrap(),
                    );
                    ui.add_space(16.0);
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        buttons(ui, theme, icons);
                    });
                });
            });
    });
}

// ---------------------------------------------------------------------------
// 顶部：当前云盘 + 同步状态 + 操作
// ---------------------------------------------------------------------------

/// 顶部通栏（设计稿 .topbar）：品牌图标 + 云盘名/切换胶囊/副标题 + 右侧状态与操作。
fn header_bar(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
    actions: &mut Vec<CloudPageAction>,
) {
    let pal = DrivePal::new(theme);
    let full_w = ui.available_width().max(320.0);
    let narrow = full_w < 620.0;
    let pad_x = if full_w <= 760.0 { 14.0 } else { 20.0 };
    let side = ((full_w - 940.0) * 0.5).max(0.0) + pad_x;
    let inner_w = (full_w - side * 2.0).max(260.0);
    // 设计稿 .topbar-inner：padding 9px 20px；品牌图标 34、按钮 30。
    let total_h = if narrow { 9.0 + 36.0 + 10.0 + 30.0 + 9.0 } else { 9.0 + 36.0 + 9.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(full_w, total_h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0.0, pal.topbar);
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, pal.border),
    );

    let inner_rect = Rect::from_min_size(
        pos2(rect.left() + side, rect.top() + 9.0),
        vec2(inner_w, total_h - 18.0),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    child.spacing_mut().item_spacing = vec2(0.0, 0.0);

    let logged_out = state.is_official_active() && state.official.is_none();
    let ready = matches!(
        state.workspace.get(state.active_id()),
        Some(WorkspaceState::Ready(_))
    );
    let can_operate = !logged_out && ready && !state.is_read_only_view();
    let can_refresh = !logged_out && ready;
    let not_ready_notice = if let Some(msg) = state.is_read_only_notice() {
        msg.to_string()
    } else if logged_out {
        "请先登录 Markd 账号后再上传或新建".to_string()
    } else {
        "云盘尚未就绪，请先完成初始化".to_string()
    };

    let mut brand = |ui: &mut Ui, state: &mut CloudUiState, actions: &mut Vec<CloudPageAction>| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            // 34×34 蓝紫渐变品牌图标（140deg：#5b8cff → #3b6ef5 → #7c5cff）
            let (chip, chip_resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(
                chip.translate(vec2(0.0, 3.0)).expand(1.0),
                CornerRadius::same(10),
                Color32::from_rgba_unmultiplied(59, 110, 245, 40),
            );
            gradient_round_rect_stops(
                &p,
                chip,
                10.0,
                &[
                    (0.0, Color32::from_rgb(91, 140, 255)),
                    (0.52, Color32::from_rgb(59, 110, 245)),
                    (1.0, Color32::from_rgb(124, 92, 255)),
                ],
                false,
            );
            // inset 0 1px 0 rgba(255,255,255,.35)
            p.line_segment(
                [
                    pos2(chip.left() + 5.0, chip.top() + 1.3),
                    pos2(chip.right() - 5.0, chip.top() + 1.3),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
            );
            // 白色云朵 + 云内上传箭头（设计稿 svg 19×19）
            let cloud_rect = Rect::from_center_size(chip.center(), vec2(20.0, 20.0));
            icons.paint_ui(ui, cloud_rect, "arch:cloud", 20.0, Color32::WHITE);
            let c = chip.center();
            let arrow = Stroke::new(1.5, Color32::WHITE);
            p.line_segment([pos2(c.x, c.y + 4.4), pos2(c.x, c.y + 0.3)], arrow);
            p.line_segment([pos2(c.x - 2.1, c.y + 2.3), pos2(c.x, c.y + 0.3)], arrow);
            p.line_segment([pos2(c.x + 2.1, c.y + 2.3), pos2(c.x, c.y + 0.3)], arrow);
            let _ = chip_resp;

            let title = state.active_name();
            let role = if state.is_read_only_view() {
                "备份云盘"
            } else {
                "主云盘"
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    ui.label(RichText::new(&title).size(14.5).strong().color(pal.text));
                    provider_switcher_pill(ui, &pal, state, actions);
                });
                let sub = format!("{role} · {title}");
                ui.label(RichText::new(sub).size(11.0).color(pal.muted));
            });
        });
    };

    if !narrow {
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            brand(ui, state, actions);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                drive_header_controls(ui, &pal, state, can_operate, can_refresh, &not_ready_notice);
            });
        });
    } else {
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            brand(ui, state, actions);
        });
        child.add_space(10.0);
        child.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                drive_header_controls(ui, &pal, state, can_operate, can_refresh, &not_ready_notice);
            });
        });
    }
}

/// 顶部标题旁的云盘切换胶囊（「主 ⌄」，设计稿 .brand-switch）。
fn provider_switcher_pill(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    actions: &mut Vec<CloudPageAction>,
) {
    let mut options: Vec<(String, String)> = vec![(
        OFFICIAL_PROVIDER_ID.to_string(),
        "Markd 官方云盘".to_string(),
    )];
    for (c, _) in &state.providers {
        options.push((c.id.clone(), c.name.clone()));
    }
    let cur = state.active_id().to_string();
    let role = state.provider_role_label(state.active_id());
    let short = match role {
        "主" => "主",
        "备份" => "备份",
        _ => "未启用",
    };
    let g = ui
        .painter()
        .layout_no_wrap(short.to_string(), FontId::proportional(11.0), Color32::PLACEHOLDER);
    let w = g.size().x + 3.0 + 10.0 + 14.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect,
        CornerRadius::same(10),
        if hovered { pal.primary_soft } else { pal.surface_subtle },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(
            1.0,
            if hovered {
                Color32::from_rgb(201, 217, 255)
            } else {
                pal.border
            },
        ),
        StrokeKind::Inside,
    );
    let fg = if hovered { pal.primary } else { pal.secondary };
    painter.galley(
        pos2(rect.left() + 7.0, rect.center().y - g.size().y * 0.5),
        g.clone(),
        fg,
    );
    // chevron（10×10，stroke 2.5）
    let cx = rect.left() + 7.0 + g.size().x + 3.0 + 5.0;
    let cy = rect.center().y;
    painter.line_segment(
        [pos2(cx - 2.6, cy - 1.4), pos2(cx, cy + 1.2)],
        Stroke::new(1.7, fg),
    );
    painter.line_segment(
        [pos2(cx, cy + 1.2), pos2(cx + 2.6, cy - 1.4)],
        Stroke::new(1.7, fg),
    );
    let resp = resp
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("切换云盘");
    let popup_w = 226.0;
    egui::Popup::menu(&resp)
        .gap(6.0)
        .width(popup_w)
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(9)
                .inner_margin(Margin::same(4))
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 28,
                    spread: 0,
                    color: if is_dark_like(pal) {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 80)
                    } else {
                        Color32::from_rgba_unmultiplied(24, 42, 84, 30)
                    },
                }),
        )
        .show(|ui| {
            ui.set_width(popup_w - 8.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
            for (id, name) in &options {
                let selected = *id == cur;
                let r = state.provider_role_label(id);
                let label = if r == "主" {
                    format!("{name}（主云盘）")
                } else if r == "备份" {
                    format!("{name}（备份 · 只读）")
                } else {
                    format!("{name}（未启用备份）")
                };
                let (row, rresp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                if selected {
                    ui.painter()
                        .rect_filled(row, CornerRadius::same(6), pal.primary_soft);
                } else if rresp.hovered() {
                    ui.painter().rect_filled(
                        row,
                        CornerRadius::same(6),
                        pal.surface_subtle,
                    );
                }
                let col = if selected { pal.primary } else { pal.text };
                let lg = ui.painter().layout_no_wrap(
                    label,
                    FontId::proportional(11.5),
                    Color32::PLACEHOLDER,
                );
                let clip = Rect::from_min_max(
                    pos2(row.left() + 8.0, row.top()),
                    pos2(row.right() - if selected { 24.0 } else { 8.0 }, row.bottom()),
                );
                ui.painter().with_clip_rect(clip).galley(
                    pos2(row.left() + 8.0, row.center().y - lg.size().y * 0.5),
                    lg,
                    col,
                );
                if selected {
                    let (cx, cy) = (row.right() - 13.0, row.center().y);
                    ui.painter().line_segment(
                        [pos2(cx - 4.0, cy), pos2(cx - 1.0, cy + 3.0)],
                        Stroke::new(1.6, pal.primary),
                    );
                    ui.painter().line_segment(
                        [pos2(cx - 1.0, cy + 3.0), pos2(cx + 4.0, cy - 3.0)],
                        Stroke::new(1.6, pal.primary),
                    );
                }
                if rresp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !selected {
                    state.active_pending = Some(id.clone());
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("管理云盘…").clicked() {
                actions.push(CloudPageAction::ManageProviders);
                ui.close();
            }
        });
}

fn drive_header_controls(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    can_refresh: bool,
    not_ready_notice: &str,
) {
    ui.spacing_mut().item_spacing.x = 7.0;
    // right_to_left：从最右的刷新开始依次向左排
    let spin = state.refresh_spin_progress();
    if drive_refresh_button(ui, pal, spin).clicked() {
        if !can_refresh {
            state.last_notice = Some(not_ready_notice.to_string());
        } else {
            state.last_error = None;
            state.refresh_with_animation();
        }
    }
    if can_operate {
        let syncing = state.syncing || state.uploading > 0;
        if drive_button(
            ui,
            pal,
            "立即同步",
            Some(DIcon::Refresh),
            DBtnKind::Primary,
            None,
        )
        .clicked()
            && !syncing
        {
            state.sync_now();
        }
        drive_sync_pill(ui, pal, state);
    }
    if drive_button(
        ui,
        pal,
        "云功能设置",
        Some(DIcon::Settings),
        DBtnKind::Default,
        None,
    )
    .clicked()
    {
        state.folder_panel_open = !state.folder_panel_open;
        if state.folder_panel_open {
            state.folder_refresh();
        }
    }
}

fn drive_refresh_button(ui: &mut Ui, pal: &DrivePal, spin: Option<f32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hovered = resp.hovered();
    let down = resp.is_pointer_button_down_on();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        let bg = if down {
            Color32::from_rgb(245, 247, 252)
        } else if hovered {
            Color32::from_rgb(251, 252, 255)
        } else {
            pal.surface
        };
        painter.rect_filled(
            rect.translate(vec2(0.0, 1.0)),
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(20, 35, 70, 10),
        );
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if hovered {
                    Color32::from_rgb(185, 198, 220)
                } else {
                    pal.border_strong
                },
            ),
            StrokeKind::Inside,
        );
        let rotation = spin
            .map(|p| {
                let e = 1.0 - (1.0 - p).powi(3);
                e * std::f32::consts::TAU
            })
            .unwrap_or(0.0);
        paint_refresh_icon(&painter, rect.center(), 5.2, rotation, pal.text);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("刷新当前目录文件")
}

fn drive_sync_pill(ui: &mut Ui, pal: &DrivePal, state: &CloudUiState) {
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    let syncing = state.syncing || state.uploading > 0 || pending > 0;
    let (text, fg, bg, border) = if syncing {
        (
            if state.syncing || state.uploading > 0 {
                "同步中".to_string()
            } else {
                format!("待同步 {pending}")
            },
            pal.primary,
            pal.primary_soft,
            Color32::from_rgb(205, 220, 255),
        )
    } else if state.sync_state.offline {
        (
            "离线".to_string(),
            pal.secondary,
            pal.surface_subtle,
            pal.border,
        )
    } else {
        (
            "已同步".to_string(),
            pal.success,
            pal.success_soft,
            Color32::from_rgb(199, 237, 220),
        )
    };
    let g = ui
        .painter()
        .layout_no_wrap(text, FontId::proportional(11.5), Color32::PLACEHOLDER);
    // 胶囊：padding 4px 10px、圆点 6、gap 6、上下边框 1
    let w = g.size().x + 10.0 * 2.0 + 6.0 + 6.0 + 2.0;
    let h = (g.size().y + 8.0 + 2.0).max(24.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter().clone();
    let pill_r = (h * 0.5).round().clamp(0.0, 255.0) as u8;
    painter.rect_filled(rect, CornerRadius::same(pill_r), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(pill_r),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let dc = pos2(rect.left() + 11.0 + 3.0, rect.center().y);
    // box-shadow: 0 0 0 2px currentColor(.14)
    painter.circle_filled(dc, 5.0, alpha(fg, 36));
    let pulse = if syncing {
        0.55 + 0.45 * (ui.input(|i| i.time) as f32 * 4.0).sin().abs()
    } else {
        1.0
    };
    painter.circle_filled(dc, 3.0, fg.gamma_multiply(pulse));
    let tx = rect.left() + 11.0 + 6.0 + 6.0;
    painter.galley(
        pos2(tx, rect.center().y - g.size().y * 0.5),
        g.clone(),
        fg,
    );
    painter.galley(
        pos2(tx + 0.3, rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );
}

// ---------------------------------------------------------------------------
// 工具栏
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 左侧目录树
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 路径面包屑
// ---------------------------------------------------------------------------

fn path_bar(ui: &mut Ui, theme: &Theme, state: &mut CloudUiState) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let root_label = state.active_name();
        let mut target: Option<String> = None;
        if crumb(ui, theme, &root_label, state.cwd.is_empty()).clicked() && !state.cwd.is_empty() {
            target = Some(String::new());
        }
        let cwd = state.cwd.clone();
        let mut acc = String::new();
        for seg in cwd.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            chevron(ui, theme);
            let is_last = acc.len() == cwd.len();
            if crumb(ui, theme, seg, is_last).clicked() && !is_last {
                target = Some(acc.clone());
            }
        }
        if let Some(t) = target {
            state.enter_dir(t);
        }
    });
}

// ---------------------------------------------------------------------------
// 云盘主页列表 / 网格（设计稿 markd-cloud-drive.html 1:1 样式）
// ---------------------------------------------------------------------------

const D_ROW_H: f32 = 44.0;
const ROW_H: f32 = 44.0;
const D_HEAD_H: f32 = 32.0;
const D_FOOT_H: f32 = 34.0;
const D_CARD_HEAD_H: f32 = 38.0;
const D_PAD: f32 = 16.0;

struct DCols {
    name_x: f32,
    name_max_w: f32,
    size_x: f32,
    time_x: f32,
    status_x: f32,
    act_right: f32,
}

fn d_columns(w: f32) -> DCols {
    // 设计稿 colgroup：37% / 10% / 18% / 11% / 24%，单元格左右内边距 16。
    let f_name = if w < 719.0 { 0.34 } else { 0.37 };
    let f_size = 0.10;
    let f_time = if w < 719.0 { 0.19 } else { 0.18 };
    let pad = if w < 520.0 { 10.0 } else { D_PAD };
    let c1 = w * f_name;
    let c2 = c1 + w * f_size;
    let c3 = c2 + w * f_time;
    let name_x = pad;
    let name_max_w = (c1 - name_x - 10.0).max(60.0);
    DCols {
        name_x,
        name_max_w,
        size_x: c1 + pad,
        time_x: c2 + pad,
        status_x: c3 + pad,
        act_right: w - pad,
    }
}

fn draw_pill_badge(
    painter: &egui::Painter,
    left: f32,
    cy: f32,
    text: &str,
    fg: Color32,
    bg: Color32,
    dot: bool,
) {
    // 设计稿 .badge：字号 11、padding 2px 8px、圆点 4、gap 4。
    let g = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), fg);
    let dot_w = if dot { 4.0 + 4.0 } else { 0.0 };
    let w = g.size().x + dot_w + 16.0;
    let pill = Rect::from_min_size(pos2(left, cy - 10.0), vec2(w, 20.0));
    painter.rect_filled(pill, CornerRadius::same(10), bg);
    if dot {
        painter.circle_filled(pos2(left + 8.0 + 2.0, cy), 2.0, fg);
    }
    let tx = left + 8.0 + dot_w;
    painter.galley(
        pos2(tx, cy - g.size().y * 0.5),
        g.clone(),
        fg,
    );
    painter.galley(
        pos2(tx + 0.25, cy - g.size().y * 0.5),
        g,
        fg,
    );
}

fn drive_status_badge(
    painter: &egui::Painter,
    pal: &DrivePal,
    left: f32,
    cy: f32,
    is_dir: bool,
    cached: bool,
) {
    if is_dir {
        draw_pill_badge(
            painter,
            left,
            cy,
            "目录",
            pal.muted,
            if is_dark_like(pal) {
                Color32::from_rgb(43, 52, 70)
            } else {
                Color32::from_rgb(241, 243, 248)
            },
            true,
        );
    } else if cached {
        draw_pill_badge(
            painter,
            left,
            cy,
            "已缓存",
            pal.success,
            pal.success_soft,
            true,
        );
    } else {
        draw_pill_badge(
            painter,
            left,
            cy,
            "仅云端",
            pal.primary,
            pal.primary_soft,
            true,
        );
    }
}

/// 顶部范围标签：全部文件 / 最近访问 / 收藏 / 回收站 + 类型 / 时间过滤 + 传输 / 冲突中心入口。
fn drive_scope_bar(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) {
    let conflict_count = state.conflicts.iter().filter(|c| !c.resolved).count();
    let active_tasks = state
        .transfers
        .iter()
        .filter(|t| matches!(t.state, TransferTaskState::Running | TransferTaskState::Queued))
        .count();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for scope in [
            CloudScope::Files,
            CloudScope::Recent,
            CloudScope::Favorites,
            CloudScope::Trash,
        ] {
            let active = state.cloud_scope == scope;
            let label = match scope {
                CloudScope::Trash if !state.trash_entries.is_empty() => {
                    format!("{} {}", scope.label(), state.trash_entries.len())
                }
                _ => scope.label().to_string(),
            };
            if drive_button(
                ui,
                pal,
                &label,
                None,
                if active { DBtnKind::Primary } else { DBtnKind::Default },
                None,
            )
            .clicked()
            {
                state.set_cloud_scope(scope);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let tlabel = if active_tasks > 0 {
                format!("传输队列 · {active_tasks}")
            } else {
                "传输队列".to_string()
            };
            if drive_button(
                ui,
                pal,
                &tlabel,
                Some(DIcon::Download),
                DBtnKind::Sm,
                None,
            )
            .clicked()
            {
                state.transfer_panel_open = !state.transfer_panel_open;
                state.conflict_center_open = false;
            }
            if conflict_count > 0
                && drive_button(
                    ui,
                    pal,
                    &format!("冲突 {conflict_count}"),
                    None,
                    DBtnKind::SmDanger,
                    None,
                )
                .clicked()
            {
                state.conflict_center_open = !state.conflict_center_open;
                state.transfer_panel_open = false;
            }
        });
    });
    if state.cloud_scope != CloudScope::Trash {
        ui.add_space(7.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let kind_label = match state.filter_kind {
                1 => "类型：文件夹",
                2 => "类型：Markdown",
                3 => "类型：其他",
                _ => "类型：全部",
            };
            if drive_button(ui, pal, kind_label, None, DBtnKind::Sm, None).clicked() {
                state.filter_kind = (state.filter_kind + 1) % 4;
            }
            let time_label = match state.filter_time {
                1 => "时间：7 天内",
                2 => "时间：30 天内",
                _ => "时间：不限",
            };
            if drive_button(ui, pal, time_label, None, DBtnKind::Sm, None).clicked() {
                state.filter_time = (state.filter_time + 1) % 3;
            }
            if state.cloud_scope == CloudScope::Recent
                && drive_button(ui, pal, "清空最近记录", None, DBtnKind::Sm, None).clicked()
            {
                state.clear_recent();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("按住 ⌘/Ctrl 点击条目可多选")
                        .size(11.0)
                        .color(pal.muted),
                );
            });
        });
    }
}

fn now_ms_page() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn trash_entry_matches_kind_time(
    e: &markd_core_cloud::TrashEntry,
    filter_kind: u8,
    filter_time: u8,
    now: i64,
) -> bool {
    let kind_ok = match filter_kind {
        1 => e.is_dir,
        2 => !e.is_dir && (e.name.ends_with(".md") || e.name.ends_with(".markdown")),
        3 => !e.is_dir && !(e.name.ends_with(".md") || e.name.ends_with(".markdown")),
        _ => true,
    };
    let time_ok = match filter_time {
        1 => e.deleted_at_ms >= now - 7 * 24 * 60 * 60 * 1000,
        2 => e.deleted_at_ms >= now - 30 * 24 * 60 * 60 * 1000,
        _ => true,
    };
    kind_ok && time_ok
}

/// 回收站面板：列表 + 恢复 / 彻底删除 / 清空（均带二次确认）。
fn drive_trash_area(
    ui: &mut Ui,
    _theme: &Theme,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
) {
    let pal = *pal;
    let w = ui.available_width().max(320.0);
    let card_h = ui.available_height().max(280.0);
    let now = now_ms_page();
    let query = state.inline.search.trim().to_lowercase();
    let entries: Vec<markd_core_cloud::TrashEntry> = state
        .trash_entries
        .iter()
        .filter(|e| {
            (query.is_empty()
                || e.name.to_lowercase().contains(&query)
                || e.parent.to_lowercase().contains(&query))
                && trash_entry_matches_kind_time(e, state.filter_kind, state.filter_time, now)
        })
        .cloned()
        .collect();
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: pal.shadow,
        })
        .show(ui, |ui| {
            ui.set_width(w);
            ui.set_min_height((card_h - 2.0).max(260.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (head, _) = ui.allocate_exact_size(vec2(w, D_CARD_HEAD_H), Sense::hover());
            let hp = ui.painter().clone();
            let f_ic = Rect::from_center_size(
                pos2(head.left() + D_PAD + 7.5, head.center().y),
                vec2(15.0, 15.0),
            );
            paint_dicon(&hp, f_ic, DIcon::Delete, pal.primary, 1.9);
            paint_dtext(
                &hp,
                pos2(head.left() + D_PAD + 22.0, head.center().y),
                Align2::LEFT_CENTER,
                "回收站",
                13.5,
                pal.text,
                true,
            );
            paint_dtext(
                &hp,
                pos2(head.left() + D_PAD + 72.0, head.center().y),
                Align2::LEFT_CENTER,
                &format!("共 {} 项 · 默认保留 30 天", entries.len()),
                11.0,
                pal.muted,
                false,
            );
            // 右侧清空按钮
            let mut clear_now = false;
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_min_max(
                    pos2(head.right() - D_PAD - 112.0, head.top() + 7.0),
                    pos2(head.right() - D_PAD, head.bottom() - 7.0),
                )),
                |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if state.trash_confirm_empty {
                            if drive_button(
                                ui,
                                &pal,
                                "确认清空",
                                None,
                                DBtnKind::SmDanger,
                                None,
                            )
                            .clicked()
                            {
                                clear_now = true;
                            }
                            if drive_button(ui, &pal, "取消", None, DBtnKind::Sm, None).clicked() {
                                state.trash_confirm_empty = false;
                            }
                        } else if drive_button(
                            ui,
                            &pal,
                            "清空回收站",
                            Some(DIcon::Delete),
                            DBtnKind::Sm,
                            None,
                        )
                        .clicked()
                        {
                            state.trash_confirm_empty = true;
                        }
                    });
                },
            );
            if clear_now && can_operate {
                state.empty_trash();
                state.trash_confirm_empty = false;
            }
            hp.line_segment(
                [head.left_bottom(), head.right_bottom()],
                Stroke::new(1.0, pal.border),
            );
            if state.trash_loading {
                drive_empty_state(
                    ui,
                    &pal,
                    true,
                    false,
                    false,
                    card_h - D_CARD_HEAD_H,
                    false,
                    state,
                    can_operate,
                    &mut None,
                );
                return;
            }
            if entries.is_empty() {
                drive_empty_state(
                    ui,
                    &pal,
                    false,
                    false,
                    true,
                    card_h - D_CARD_HEAD_H,
                    false,
                    state,
                    can_operate,
                    &mut None,
                );
                ui.painter().text(
                    pos2(ui.min_rect().center().x, ui.min_rect().center().y + 80.0),
                    Align2::CENTER_CENTER,
                    "回收站是空的",
                    FontId::proportional(13.0),
                    pal.muted,
                );
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(format!("cloud_drive_trash:{}", state.active_id()))
                .auto_shrink([false, false])
                .max_height(card_h - D_CARD_HEAD_H - D_FOOT_H)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    for (idx, e) in entries.iter().enumerate() {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(w, 58.0), Sense::hover());
                        let p = ui.painter().clone();
                        if idx % 2 == 1 {
                            p.rect_filled(rect, 0.0, pal.row_hover);
                        }
                        p.line_segment(
                            [
                                pos2(rect.left() + D_PAD, rect.bottom()),
                                pos2(rect.right() - D_PAD, rect.bottom()),
                            ],
                            Stroke::new(1.0, pal.row_line),
                        );
                        let ir = Rect::from_center_size(
                            pos2(rect.left() + D_PAD + 15.0, rect.center().y),
                            vec2(26.0, 26.0),
                        );
                        paint_drive_file_icon(&p, ir, &pal, e.is_dir, &e.name);
                        let tx = rect.left() + D_PAD + 40.0;
                        let max_w = (w - D_PAD * 2.0 - 40.0 - 200.0).max(120.0);
                        let g = ellipsis_galley(ui, &e.name, 12.5, pal.text, max_w);
                        p.galley(pos2(tx, rect.center().y - 15.0), g, pal.text);
                        let where_txt = if e.parent.is_empty() {
                            "根目录".to_string()
                        } else {
                            e.parent.clone()
                        };
                        let mut meta = format!(
                            "{} · 剩余 {} 天",
                            where_txt,
                            e.remaining_days(now)
                        );
                        if e.is_dir {
                            meta.push_str(&format!(" · {} 个文件", e.item_count));
                        } else {
                            meta.push_str(&format!(" · {}", human_size(e.size)));
                        }
                        let mg = ellipsis_galley(ui, &meta, 11.0, pal.muted, max_w);
                        p.galley(pos2(tx, rect.center().y + 4.0), mg, pal.muted);
                        // 右侧操作按钮
                        let btn_rect = Rect::from_min_max(
                            pos2(rect.right() - D_PAD - 178.0, rect.top() + 14.0),
                            pos2(rect.right() - D_PAD, rect.bottom() - 14.0),
                        );
                        let mut restore = false;
                        let mut purge = false;
                        let mut cancel = false;
                        let confirming =
                            state.trash_confirm_purge.as_deref() == Some(e.file_id.as_str());
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .max_rect(btn_rect)
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        child.spacing_mut().item_spacing.x = 6.0;
                        if confirming {
                            if drive_button(&mut child, &pal, "确认删除", None, DBtnKind::SmDanger, None)
                                .clicked()
                            {
                                purge = true;
                            }
                            if drive_button(&mut child, &pal, "取消", None, DBtnKind::Sm, None).clicked()
                            {
                                cancel = true;
                            }
                        } else {
                            if drive_button(
                                &mut child,
                                &pal,
                                "恢复",
                                None,
                                DBtnKind::SmPrimary,
                                None,
                            )
                            .clicked()
                            {
                                restore = true;
                            }
                            if drive_button(
                                &mut child,
                                &pal,
                                "彻底删除",
                                None,
                                DBtnKind::SmDanger,
                                None,
                            )
                            .clicked()
                            {
                                state.trash_confirm_purge = Some(e.file_id.clone());
                            }
                        }
                        if restore && can_operate {
                            state.restore_trash(&e.file_id, &e.name);
                        }
                        if purge && can_operate {
                            state.purge_trash(&e.file_id);
                            state.trash_confirm_purge = None;
                        }
                        if cancel {
                            state.trash_confirm_purge = None;
                        }
                    }
                });
            // footer
            let (foot, _) = ui.allocate_exact_size(vec2(w, D_FOOT_H), Sense::hover());
            let fp = ui.painter().clone();
            fp.rect_filled(
                foot,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 11,
                    se: 11,
                },
                pal.foot_bg,
            );
            fp.line_segment(
                [foot.left_top(), foot.right_top()],
                Stroke::new(1.0, pal.border),
            );
            fp.text(
                pos2(foot.left() + D_PAD, foot.center().y),
                Align2::LEFT_CENTER,
                "删除的文件会先进入回收站，到期后自动清理",
                FontId::proportional(11.0),
                pal.muted,
            );
        });
}

/// 多选批量操作条（已选 N 项 + 收藏 / 移动 / 复制 / 删除 / 取消）。
fn drive_batch_bar(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState, w: f32) -> bool {
    let count = state.batch_selected.len();
    if count == 0 {
        return false;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, pal.primary_soft);
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, pal.border),
    );
    let items = state.selected_batch_items();
    let inner = rect.shrink2(vec2(D_PAD, 7.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 6.0;
    child.label(
        RichText::new(format!("已选 {count} 项"))
            .size(12.0)
            .strong()
            .color(pal.primary),
    );
    if drive_button(&mut child, pal, "收藏", None, DBtnKind::Sm, None).clicked() {
        state.batch_toggle_favorite();
    }
    if drive_button(&mut child, pal, "移动", None, DBtnKind::Sm, None).clicked() {
        state.open_batch_transfer_dialog(TransferMode::Move, items.clone());
    }
    if drive_button(&mut child, pal, "复制", None, DBtnKind::Sm, None).clicked() {
        state.open_batch_transfer_dialog(TransferMode::Copy, items.clone());
    }
    if drive_button(&mut child, pal, "删除", None, DBtnKind::SmDanger, None).clicked() {
        state.open_batch_delete_dialog();
    }
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if drive_button(ui, pal, "取消选择", None, DBtnKind::Sm, None).clicked() {
            state.clear_batch_selection();
        }
    });
    true
}

fn drive_list_area(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
) {
    let pal = *pal;
    let w = ui.available_width().max(320.0);
    let card_h = ui.available_height().max(280.0);
    let mut blank_menu_at: Option<Pos2> = None;
    let mut item_menu_at: Option<ItemMenuState> = None;

    let loading = state.listing;
    let creating = state.inline.new_folder.clone();
    let creating_file = state.inline.new_file.clone();
    let filter = state.inline.search.trim().to_lowercase();
    let scope = state.cloud_scope;
    let now = now_ms_page();
    let kind_filter = state.filter_kind;
    let time_filter = state.filter_time;
    let base: Vec<CloudFileMeta> = match scope {
        CloudScope::Files => {
            if filter.is_empty() {
                state.files.clone()
            } else if state.all_files.is_empty() {
                state.files.clone()
            } else {
                state.all_files.clone()
            }
        }
        CloudScope::Recent => state.recent_metas(),
        CloudScope::Favorites => state.favorite_metas(),
        CloudScope::Trash => Vec::new(),
    };
    let day_ms = 24 * 60 * 60 * 1000i64;
    let mut files: Vec<CloudFileMeta> = base
        .into_iter()
        .filter(|f| {
            if f.deleted {
                return false;
            }
            let query_ok = filter.is_empty()
                || f.name.to_lowercase().contains(&filter)
                || f.rel_path().to_lowercase().contains(&filter);
            let kind_ok = match kind_filter {
                1 => f.is_dir(),
                2 => {
                    !f.is_dir()
                        && (f.name.to_lowercase().ends_with(".md")
                            || f.name.to_lowercase().ends_with(".markdown"))
                }
                3 => {
                    !f.is_dir()
                        && !(f.name.to_lowercase().ends_with(".md")
                            || f.name.to_lowercase().ends_with(".markdown"))
                }
                _ => true,
            };
            let time_ok = match time_filter {
                1 => f.updated_at_ms >= now - 7 * day_ms,
                2 => f.updated_at_ms >= now - 30 * day_ms,
                _ => true,
            };
            query_ok && kind_ok && time_ok
        })
        .collect();
    let global_view = !filter.is_empty() || matches!(scope, CloudScope::Recent | CloudScope::Favorites);
    let sort_key = state.cloud_sort_key;
    let sort_desc = state.cloud_sort_desc;
    files.sort_by(|a, b| {
        let ad = a.is_dir();
        let bd = b.is_dir();
        if ad != bd {
            return if ad {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        let ord = match sort_key {
            1 => a.size.cmp(&b.size),
            2 => a.updated_at_ms.cmp(&b.updated_at_ms),
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        };
        let ord = if sort_desc { ord.reverse() } else { ord };
        ord.then_with(|| a.name.cmp(&b.name))
    });
    let filtered_count = files.len();
    let has_creating = creating.is_some() || creating_file.is_some();
    let search_active = !filter.is_empty()
        || !matches!(scope, CloudScope::Files)
        || kind_filter > 0
        || time_filter > 0;

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: pal.shadow,
        })
        .show(ui, |ui| {
            ui.set_width(w);
            ui.set_min_height((card_h - 2.0).max(260.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // ---- 卡片头：文件夹图标 + 当前云盘名 + 「共 N 项」胶囊 ----
            let (head, _) = ui.allocate_exact_size(vec2(w, D_CARD_HEAD_H), Sense::hover());
            let hp = ui.painter().clone();
            let f_ic = Rect::from_center_size(
                pos2(head.left() + D_PAD + 7.5, head.center().y),
                vec2(15.0, 15.0),
            );
            paint_dicon(&hp, f_ic, DIcon::Folder, pal.primary, 1.9);
            let header_title = if !filter.is_empty() {
                format!("搜索：{}", state.inline.search.trim())
            } else {
                match scope {
                    CloudScope::Files => state.active_name(),
                    CloudScope::Recent => "最近访问".to_string(),
                    CloudScope::Favorites => "收藏".to_string(),
                    CloudScope::Trash => "回收站".to_string(),
                }
            };
            paint_dtext(
                &hp,
                pos2(head.left() + D_PAD + 22.0, head.center().y),
                Align2::LEFT_CENTER,
                &header_title,
                13.5,
                pal.text,
                true,
            );
            let count_txt = format!("共 {filtered_count} 项");
            let cg = hp.layout_no_wrap(count_txt, FontId::proportional(11.0), Color32::PLACEHOLDER);
            let pill_w = cg.size().x + 16.0;
            let pill = Rect::from_min_size(
                pos2(head.right() - D_PAD - pill_w, head.center().y - 10.0),
                vec2(pill_w, 20.0),
            );
            hp.rect_filled(pill, CornerRadius::same(10), pal.surface_subtle);
            hp.rect_stroke(
                pill,
                CornerRadius::same(10),
                Stroke::new(1.0, pal.border),
                StrokeKind::Inside,
            );
            hp.galley(
                pos2(
                    pill.center().x - cg.size().x * 0.5,
                    pill.center().y - cg.size().y * 0.5,
                ),
                cg,
                pal.secondary,
            );

            // ---- 多选批量操作条 ----
            if drive_batch_bar(ui, &pal, state, w) {
                // 批量条自带底部分隔线；继续渲染列表 / 网格
            }

            // ---- 列表表头（仅列表视图显示） ----
            let save_cols = d_columns(w);
            if !state.cloud_view_grid {
                let (hrect, _) = ui.allocate_exact_size(vec2(w, D_HEAD_H), Sense::hover());
                let hpainter = ui.painter().clone();
                hpainter.rect_filled(hrect, 0.0, pal.surface_subtle);
                hpainter.line_segment(
                    [hrect.left_top(), hrect.right_top()],
                    Stroke::new(1.0, pal.border),
                );
                hpainter.line_segment(
                    [hrect.left_bottom(), hrect.right_bottom()],
                    Stroke::new(1.0, pal.border),
                );
                let hy = hrect.center().y;
                let mut sort_click: Option<u8> = None;
                let mut draw_sort_head = |left: f32, right: f32, x0: f32, label: &str, key: u8| {
                    let rect = Rect::from_min_max(
                        pos2(hrect.left() + left, hrect.top()),
                        pos2(hrect.left() + right, hrect.bottom()),
                    );
                    let resp = ui.interact(
                        rect,
                        ui.scope_id().with(("cloud_sort_head", key)),
                        Sense::click(),
                    );
                    let active = sort_key == key;
                    let x = hrect.left() + x0;
                    let fg = if active || resp.hovered() {
                        pal.primary
                    } else {
                        pal.muted
                    };
                    let g = hpainter.layout_no_wrap(
                        label.to_string(),
                        FontId::proportional(11.0),
                        Color32::PLACEHOLDER,
                    );
                    hpainter.galley(pos2(x, hy - g.size().y * 0.5), g.clone(), fg);
                    hpainter.galley(pos2(x + 0.25, hy - g.size().y * 0.5), g.clone(), fg);
                    let arrow = if active {
                        if sort_desc { "▼" } else { "▲" }
                    } else {
                        "↕"
                    };
                    let acolor = if active {
                        pal.primary
                    } else {
                        alpha(pal.muted, 115)
                    };
                    hpainter.text(
                        pos2(x + g.size().x + 4.0, hy),
                        Align2::LEFT_CENTER,
                        arrow,
                        FontId::proportional(9.0),
                        acolor,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        sort_click = Some(key);
                    }
                };
                let col1 = w * if w < 719.0 { 0.34 } else { 0.37 };
                let col2 = col1 + w * 0.10;
                let col3 = col2 + w * if w < 719.0 { 0.19 } else { 0.18 };
                draw_sort_head(0.0, col1, save_cols.name_x, "名称", 0);
                draw_sort_head(col1, col2, save_cols.size_x - hrect.left(), "大小", 1);
                draw_sort_head(col2, col3, save_cols.time_x - hrect.left(), "修改时间", 2);
                paint_dtext(
                    &hpainter,
                    pos2(hrect.left() + save_cols.status_x, hy),
                    Align2::LEFT_CENTER,
                    "状态",
                    11.0,
                    pal.muted,
                    true,
                );
                paint_dtext(
                    &hpainter,
                    pos2(hrect.right() - D_PAD, hy),
                    Align2::RIGHT_CENTER,
                    "操作",
                    11.0,
                    pal.muted,
                    true,
                );
                if let Some(k) = sort_click {
                    if state.cloud_sort_key == k {
                        state.cloud_sort_desc = !state.cloud_sort_desc;
                    } else {
                        state.cloud_sort_key = k;
                        state.cloud_sort_desc = false;
                    }
                }
            }

            // 行尾到列表底部之间的空白：右键也能弹出菜单
            let pointer_released = ui.input(|i| i.pointer.any_released());
            let pointer_pos = ui.ctx().pointer_interact_pos();
            let dragging_entry = state.drag_entry.clone();

            let mut open_id: Option<String> = None;
            let mut enter_id: Option<String> = None;
            let mut version_req: Option<(String, i64)> = None;
            let mut shortcut_click: Option<(String, bool, String)> = None;
            let mut shortcut_remove: Option<String> = None;
            let mut drag_drop_folder: Option<String> = None;

            let body_h = (ui.available_height() - D_FOOT_H - 2.0).max(120.0);

            let show_loading = loading && state.files.is_empty() && !has_creating;
            let show_empty = !show_loading && files.is_empty() && !has_creating;

            if state.cloud_view_grid {
                // ================= 网格视图 =================
                let scroll_opacity = state.list_reveal_opacity();
                egui::ScrollArea::vertical()
                    .id_salt(format!("cloud_drive_grid:{}:{}:{:?}", state.active_id(), state.cwd, state.cloud_scope))
                    .auto_shrink([false, false])
                    .max_height(body_h)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        if scroll_opacity < 0.999 {
                            ui.set_opacity(scroll_opacity);
                        }
                        if show_loading {
                            drive_empty_state(
                                ui,
                                &pal,
                                true,
                                false,
                                false,
                                body_h,
                                false,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            return;
                        }
                        if show_empty {
                            drive_empty_state(
                                ui,
                                &pal,
                                false,
                                state.files.is_empty(),
                                search_active,
                                body_h,
                                false,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            return;
                        }
                        let area_w = ui.available_width();
                        // 设计稿 .grid-view：padding 4px 16px 16px，minmax(165px,1fr)，gap 10。
                        ui.add_space(4.0);
                        let pad = 16.0;
                        let gap = 10.0;
                        let card_w_min = 165.0;
                        let cols_n = (((area_w - pad * 2.0 + gap) / (card_w_min + gap)).floor()
                            as usize)
                            .max(1);
                        let card_w = ((area_w - pad * 2.0 - gap * (cols_n - 1) as f32)
                            / cols_n as f32)
                            .max(120.0);
                        let card_h = 145.0;
                        for chunk in files.chunks(cols_n) {
                            let (row_rect, _) =
                                ui.allocate_exact_size(vec2(area_w, card_h + gap), Sense::hover());
                            for (ci, f) in chunk.iter().enumerate() {
                                let is_dir = f.is_dir();
                                // 位置必须相对当前滚动行 `row_rect` 的左缘计算；直接写
                                // `pad` 会落到窗口/侧栏的绝对坐标，把整组卡片推到左侧被裁掉。
                                let card = Rect::from_min_size(
                                    pos2(
                                        row_rect.left() + pad + ci as f32 * (card_w + gap),
                                        row_rect.top(),
                                    ),
                                    vec2(card_w, card_h),
                                );
                                let resp = ui.interact(
                                    card,
                                    ui.scope_id().with(("cloud_grid_card", f.file_id.as_str())),
                                    Sense::click(),
                                );
                                let hovered = resp.hovered();
                                let selected = state.batch_selected.contains(&f.file_id);
                                let painter = ui.painter().clone();
                                if hovered || selected {
                                    // 0 6px 14px rgba(37,99,235,.08)
                                    painter.rect_filled(
                                        card.translate(vec2(0.0, 4.0)).expand(1.0),
                                        CornerRadius::same(10),
                                        Color32::from_rgba_unmultiplied(37, 99, 235, 20),
                                    );
                                }
                                painter.rect_filled(
                                    card,
                                    CornerRadius::same(10),
                                    if selected { pal.primary_soft } else { pal.surface },
                                );
                                painter.rect_stroke(
                                    card,
                                    CornerRadius::same(10),
                                    Stroke::new(
                                        1.0,
                                        if selected {
                                            pal.primary
                                        } else if hovered {
                                            Color32::from_rgb(195, 214, 255)
                                        } else {
                                            pal.border
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                if selected {
                                    let chk = Rect::from_center_size(
                                        pos2(card.right() - 17.0, card.top() + 17.0),
                                        vec2(16.0, 16.0),
                                    );
                                    painter.circle_filled(chk.center(), 8.0, pal.primary);
                                    paint_dicon(
                                        &painter,
                                        chk.shrink(3.0),
                                        DIcon::Check,
                                        Color32::WHITE,
                                        2.4,
                                    );
                                }
                                if resp.secondary_clicked() {
                                    if let Some(pos) = resp
                                        .interact_pointer_pos()
                                        .or_else(|| ui.ctx().pointer_latest_pos())
                                    {
                                        item_menu_at = Some(ItemMenuState {
                                            file_id: f.file_id.clone(),
                                            name: f.name.clone(),
                                            is_dir,
                                            rel: f.rel_path(),
                                            rev: f.rev,
                                            pos,
                                        });
                                    }
                                }
                                // 图标 34×34，卡片内边距 12
                                let icon_rect = Rect::from_min_size(
                                    pos2(card.left() + 12.0, card.top() + 12.0),
                                    vec2(34.0, 34.0),
                                );
                                paint_drive_file_icon(&painter, icon_rect, &pal, is_dir, &f.name);
                                // 文件名 + 扩展名（12px）
                                let name_x = card.left() + 12.0;
                                let name_max = card.width() - 24.0;
                                let (base, ext) = split_name_ext(&f.name);
                                let ext_g = painter.layout_no_wrap(
                                    ext.to_string(),
                                    FontId::proportional(12.0),
                                    Color32::PLACEHOLDER,
                                );
                                let ext_w = if ext.is_empty() { 0.0 } else { ext_g.size().x };
                                let base_g = dtext_galley(
                                    ui,
                                    base,
                                    12.0,
                                    pal.text,
                                    false,
                                    (name_max - ext_w).max(24.0),
                                );
                                let name_y = card.top() + 55.0;
                                painter.galley(pos2(name_x, name_y), base_g.clone(), pal.text);
                                if !ext.is_empty() {
                                    painter.galley(
                                        pos2(name_x + base_g.size().x, name_y),
                                        ext_g,
                                        pal.muted,
                                    );
                                }
                                // 元信息：大小 / 状态（10.5px）
                                let meta_y = card.top() + 86.0;
                                let (left_meta, right_meta, right_fg) = if is_dir {
                                    ("文件夹".to_string(), String::new(), pal.muted)
                                } else {
                                    let cached = state.cached_ids.contains(&f.file_id);
                                    (
                                        human_size(f.size),
                                        if cached { "已缓存" } else { "仅云端" }.to_string(),
                                        if cached { pal.success } else { pal.primary },
                                    )
                                };
                                let left_meta = if global_view {
                                    let rel = f.rel_path();
                                    let parent = rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                                    if parent.is_empty() {
                                        left_meta
                                    } else {
                                        parent.to_string()
                                    }
                                } else {
                                    left_meta
                                };
                                painter.text(
                                    pos2(name_x, meta_y),
                                    Align2::LEFT_CENTER,
                                    left_meta,
                                    FontId::proportional(10.5),
                                    pal.muted,
                                );
                                if !right_meta.is_empty() {
                                    painter.text(
                                        pos2(card.right() - 12.0, meta_y),
                                        Align2::RIGHT_CENTER,
                                        right_meta,
                                        FontId::proportional(10.5),
                                        right_fg,
                                    );
                                }
                                // 分隔线 + 4 个紧凑操作图标（24 高）
                                let div_y = card.top() + 101.0;
                                painter.line_segment(
                                    [
                                        pos2(card.left() + 12.0, div_y),
                                        pos2(card.right() - 12.0, div_y),
                                    ],
                                    Stroke::new(1.0, pal.row_line),
                                );
                                let mut action_taken = false;
                                let acts = [
                                    ("history", DIcon::History, false, "历史版本"),
                                    ("download", DIcon::Download, false, "下载到本地"),
                                    ("rename", DIcon::Rename, false, "重命名"),
                                    ("delete", DIcon::Delete, true, "删除"),
                                ];
                                let mut bx = card.left() + 12.0;
                                for (key, icon, danger, tip) in acts {
                                    let br = Rect::from_min_size(
                                        pos2(bx, div_y + 6.0),
                                        vec2(21.0, 24.0),
                                    );
                                    let bresp = ui.interact(
                                        br,
                                        ui.scope_id().with((
                                            "cloud_grid_act",
                                            f.file_id.as_str(),
                                            key,
                                        )),
                                        Sense::click(),
                                    );
                                    if bresp.hovered() {
                                        painter.rect_filled(
                                            br,
                                            CornerRadius::same(6),
                                            if danger {
                                                pal.danger_soft
                                            } else {
                                                pal.primary_soft
                                            },
                                        );
                                    }
                                    let fg = if bresp.hovered() {
                                        if danger { pal.danger } else { pal.primary }
                                    } else {
                                        pal.secondary
                                    };
                                    let ir = Rect::from_center_size(br.center(), vec2(11.0, 11.0));
                                    paint_dicon(&painter, ir, icon, fg, 2.0);
                                    let bresp = bresp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(tip);
                                    if bresp.clicked() {
                                        action_taken = true;
                                        match key {
                                            "history" => {
                                                if is_dir {
                                                    state.last_notice = Some(format!(
                                                        "「{}」暂无更早的历史版本",
                                                        f.name
                                                    ));
                                                } else {
                                                    state.open_history(&f.file_id, &f.name);
                                                }
                                            }
                                            "download" => {
                                                if let Some(dir) =
                                                    rfd::FileDialog::new().pick_folder()
                                                {
                                                    if is_dir {
                                                        state.batch_download(&f.file_id, dir);
                                                    } else {
                                                        state.download_to(&f.file_id, dir);
                                                    }
                                                }
                                            }
                                            "rename" => {
                                                if !can_operate {
                                                    state.last_notice = Some(
                                                        state
                                                            .is_read_only_notice()
                                                            .unwrap_or(
                                                                "云盘尚未就绪，请先完成初始化",
                                                            )
                                                            .to_string(),
                                                    );
                                                } else {
                                                    state.cloud_view_grid = false;
                                                    state.inline.rename =
                                                        Some((f.file_id.clone(), f.name.clone()));
                                                }
                                            }
                                            _ => {
                                                if !can_operate {
                                                    state.last_notice = Some(
                                                        state
                                                            .is_read_only_notice()
                                                            .unwrap_or(
                                                                "云盘尚未就绪，请先完成初始化",
                                                            )
                                                            .to_string(),
                                                    );
                                                } else {
                                                    state.delete_dialog = Some(DeleteDialog {
                                                        file_id: f.file_id.clone(),
                                                        name: f.name.clone(),
                                                        is_dir,
                                                    });
                                                }
                                            }
                                        }
                                    }
                                    bx += 22.0;
                                }
                                if !action_taken && resp.clicked() {
                                    let multi = ui.input(|i| {
                                        i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift
                                    });
                                    if multi {
                                        state.toggle_batch_select(&f.file_id);
                                    } else {
                                        state.clear_batch_selection();
                                        if is_dir {
                                            enter_id = Some(f.file_id.clone());
                                        } else {
                                            open_id = Some(f.file_id.clone());
                                        }
                                    }
                                }
                                if hovered && !action_taken {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                            }
                        }
                        // 网格空白区域右键菜单
                        let used = ui.min_rect().height();
                        let remain = (body_h - used - 4.0).max(0.0);
                        if remain > 1.0 {
                            let (_, blank) =
                                ui.allocate_exact_size(vec2(area_w, remain), Sense::click());
                            if blank.secondary_clicked() {
                                blank_menu_at = blank
                                    .interact_pointer_pos()
                                    .or_else(|| ui.ctx().pointer_latest_pos());
                            }
                        }
                    });
            } else {
                // ================= 列表视图 =================
                let scroll_h = body_h;
                let list_opacity = state.list_reveal_opacity();
                egui::ScrollArea::vertical()
                    .id_salt(format!("cloud_drive_list:{}:{}:{:?}", state.active_id(), state.cwd, state.cloud_scope))
                    .auto_shrink([false, false])
                    .max_height(scroll_h)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        if list_opacity < 0.999 {
                            ui.set_opacity(list_opacity);
                        }
                        let row_w = ui.available_width();
                        let cols = d_columns(row_w);
                        if show_loading {
                            drive_empty_state(
                                ui,
                                &pal,
                                true,
                                false,
                                false,
                                scroll_h,
                                true,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            return;
                        }
                        // 快捷访问（根目录，仅用户主动添加后出现）
                        if state.cwd.is_empty() {
                            let quick: Vec<_> = state
                                .shortcuts
                                .iter()
                                .filter(|s| s.provider_id == state.active_id())
                                .cloned()
                                .collect();
                            if !quick.is_empty() {
                                let (bar, _) =
                                    ui.allocate_exact_size(vec2(row_w, 40.0), Sense::hover());
                                let bp = ui.painter().clone();
                                bp.line_segment(
                                    [
                                        pos2(bar.left(), bar.bottom()),
                                        pos2(bar.right(), bar.bottom()),
                                    ],
                                    Stroke::new(1.0, pal.row_line),
                                );
                                bp.text(
                                    pos2(bar.left() + D_PAD, bar.center().y),
                                    Align2::LEFT_CENTER,
                                    "快捷访问",
                                    FontId::proportional(12.0),
                                    pal.muted,
                                );
                                let mut x = bar.left() + D_PAD + 62.0;
                                for s in &quick {
                                    let galley = bp.layout_no_wrap(
                                        s.name.clone(),
                                        FontId::proportional(12.5),
                                        pal.text,
                                    );
                                    let cw = galley.size().x + 40.0;
                                    if x + cw > bar.right() - 8.0 {
                                        break;
                                    }
                                    let cr = Rect::from_min_size(
                                        pos2(x, bar.center().y - 12.0),
                                        vec2(cw, 24.0),
                                    );
                                    let id =
                                        egui::Id::unique(("cloud_shortcut", s.file_id.as_str()));
                                    let resp = ui.interact(cr, id, Sense::click());
                                    let bg = if resp.hovered() {
                                        pal.primary_soft
                                    } else {
                                        pal.surface_subtle
                                    };
                                    bp.rect_filled(cr, CornerRadius::same(12), bg);
                                    bp.galley(
                                        pos2(
                                            cr.left() + 10.0,
                                            cr.center().y - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        pal.text,
                                    );
                                    let xr = Rect::from_min_size(
                                        pos2(cr.right() - 18.0, cr.center().y - 8.0),
                                        vec2(16.0, 16.0),
                                    );
                                    let xid =
                                        egui::Id::unique(("cloud_shortcut_x", s.file_id.as_str()));
                                    let xresp = ui.interact(xr, xid, Sense::click());
                                    let xc = if xresp.hovered() {
                                        pal.danger
                                    } else {
                                        pal.muted
                                    };
                                    let c = xr.center();
                                    bp.line_segment(
                                        [c + vec2(-3.5, -3.0), c + vec2(3.5, 3.0)],
                                        Stroke::new(1.3, xc),
                                    );
                                    bp.line_segment(
                                        [c + vec2(3.5, -3.0), c + vec2(-3.5, 3.0)],
                                        Stroke::new(1.3, xc),
                                    );
                                    if xresp.clicked() {
                                        shortcut_remove = Some(s.file_id.clone());
                                    } else if resp.clicked() {
                                        shortcut_click =
                                            Some((s.file_id.clone(), s.is_dir, s.rel.clone()));
                                    }
                                    x += cw + 6.0;
                                }
                            }
                        }
                        // 新建文件夹 / 新建文件行
                        if let Some(name) = creating_file.clone() {
                            new_entry_inline_row(
                                ui, theme, icons, state, false, name, row_w, &cols,
                            );
                            if !files.is_empty() || creating.is_some() {
                                let sep = Rect::from_min_size(ui.cursor().min, vec2(row_w, 1.0));
                                ui.painter().line_segment(
                                    [sep.left_center(), sep.right_center()],
                                    Stroke::new(1.0, pal.row_line),
                                );
                            }
                        }
                        if let Some(name) = creating.clone() {
                            new_entry_inline_row(ui, theme, icons, state, true, name, row_w, &cols);
                            if !files.is_empty() {
                                let sep = Rect::from_min_size(ui.cursor().min, vec2(row_w, 1.0));
                                ui.painter().line_segment(
                                    [sep.left_center(), sep.right_center()],
                                    Stroke::new(1.0, pal.row_line),
                                );
                            }
                        }
                        if show_empty {
                            drive_empty_state(
                                ui,
                                &pal,
                                false,
                                state.files.is_empty(),
                                search_active,
                                scroll_h,
                                true,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            // 继续允许右键空白（已由 drive_empty_state 处理），直接返回
                            return;
                        }
                        if files.is_empty() && has_creating {
                            let (r, _) = ui.allocate_exact_size(vec2(row_w, 44.0), Sense::hover());
                            ui.painter().text(
                                pos2(r.left() + D_PAD, r.center().y),
                                Align2::LEFT_CENTER,
                                "输入名称后按回车创建，按 Esc 取消",
                                FontId::proportional(12.0),
                                pal.muted,
                            );
                        }
                        let total = files.len();
                        let action_text = row_w >= 719.0;
                        for (idx, f) in files.iter().enumerate() {
                            let is_dir = f.is_dir();
                            let (rect, row_resp) = ui
                                .allocate_exact_size(vec2(row_w, D_ROW_H), Sense::click_and_drag());
                            if row_resp.drag_started() {
                                state.drag_entry = Some(DragEntry {
                                    file_id: f.file_id.clone(),
                                    name: f.name.clone(),
                                    is_dir,
                                    rel: f.rel_path(),
                                });
                            }
                            if row_resp.dragged() {
                                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                            }
                            let drop_hot = is_dir
                                && dragging_entry
                                    .as_ref()
                                    .is_some_and(|d| d.file_id != f.file_id)
                                && pointer_pos.is_some_and(|p| rect.contains(p));
                            if drop_hot {
                                ui.painter().rect_filled(
                                    rect.shrink2(vec2(6.0, 2.0)),
                                    CornerRadius::same(8),
                                    alpha(pal.primary, 28),
                                );
                                if pointer_released {
                                    drag_drop_folder = Some(state.rel_in_cwd(&f.name));
                                }
                            }
                            if row_resp.secondary_clicked() {
                                if let Some(pos) = row_resp
                                    .interact_pointer_pos()
                                    .or_else(|| ui.ctx().pointer_latest_pos())
                                {
                                    item_menu_at = Some(ItemMenuState {
                                        file_id: f.file_id.clone(),
                                        name: f.name.clone(),
                                        is_dir,
                                        rel: f.rel_path(),
                                        rev: f.rev,
                                        pos,
                                    });
                                }
                            }
                            let hovered = row_resp.contains_pointer();
                            let selected = state.batch_selected.contains(&f.file_id);
                            if selected {
                                ui.painter().rect_filled(rect, 0.0, pal.primary_soft);
                            } else if hovered && !drop_hot {
                                ui.painter().rect_filled(rect, 0.0, pal.row_hover);
                            }
                            // 行分隔线
                            if idx + 1 < total {
                                let y = rect.bottom();
                                ui.painter().line_segment(
                                    [pos2(rect.left(), y), pos2(rect.right(), y)],
                                    Stroke::new(1.0, pal.row_line),
                                );
                            }
                            let mut action_taken = false;
                            let mut row_disabled_click = false;

                            let renamed = state
                                .inline
                                .rename
                                .clone()
                                .filter(|(id, _)| *id == f.file_id);
                            if let Some((_, cur)) = renamed {
                                row_disabled_click = true;
                                let mut buf = cur;
                                let box_l = rect.left() + cols.name_x + 35.0;
                                let edit_w = (cols.name_max_w - 46.0).clamp(120.0, 250.0);
                                let box_rect = Rect::from_min_max(
                                    pos2(box_l, rect.center().y - 13.0),
                                    pos2(box_l + edit_w, rect.center().y + 13.0),
                                );
                                ui.painter().rect_filled(
                                    box_rect,
                                    CornerRadius::same(8),
                                    pal.surface,
                                );
                                let inner = box_rect.shrink2(vec2(8.0, 1.0));
                                let mut child = ui.new_child(
                                    UiBuilder::new()
                                        .max_rect(inner)
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                child.style_mut().visuals.weak_text_color = Some(pal.muted);
                                let resp = child.add(
                                    egui::TextEdit::singleline(&mut buf)
                                        .frame(egui::Frame::NONE)
                                        .margin(Margin::same(0))
                                        .return_key(None)
                                        .font(FontId::proportional(12.5))
                                        .text_color(pal.text)
                                        .min_size(vec2(inner.width(), inner.height()))
                                        .align(Align2::LEFT_CENTER)
                                        .desired_width(f32::INFINITY),
                                );
                                let focused = resp.has_focus();
                                ui.painter().rect_stroke(
                                    box_rect,
                                    CornerRadius::same(8),
                                    Stroke::new(
                                        1.0,
                                        if focused {
                                            pal.primary
                                        } else {
                                            pal.border_strong
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                if !focused && ui.ctx().memory(|m| m.focused().is_none()) {
                                    resp.request_focus();
                                }
                                state.inline.rename = Some((f.file_id.clone(), buf.clone()));
                                let enter = (focused || resp.lost_focus())
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let esc = focused && ui.input(|i| i.key_pressed(egui::Key::Escape));
                                let btns_rect = Rect::from_min_max(
                                    pos2(box_rect.right() + 8.0, rect.top()),
                                    pos2(
                                        (box_rect.right() + 128.0).min(rect.right() - 8.0),
                                        rect.bottom(),
                                    ),
                                );
                                let mut child2 = ui.new_child(
                                    UiBuilder::new()
                                        .max_rect(btns_rect)
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                child2.spacing_mut().item_spacing.x = 4.0;
                                if drive_button(
                                    &mut child2,
                                    &pal,
                                    "保存",
                                    None,
                                    DBtnKind::SmPrimary,
                                    None,
                                )
                                .clicked()
                                    || enter
                                {
                                    let t = buf.trim().to_string();
                                    if !t.is_empty() && t != f.name {
                                        state.rename_entry(&f.file_id, t);
                                    }
                                    state.inline.rename = None;
                                    action_taken = true;
                                }
                                if drive_button(&mut child2, &pal, "取消", None, DBtnKind::Sm, None)
                                    .clicked()
                                    || esc
                                {
                                    state.inline.rename = None;
                                    action_taken = true;
                                }
                            } else {
                                // 26×26 文件 / 文件夹图标（设计稿 .file-icon）
                                let icon_rect = Rect::from_center_size(
                                    pos2(rect.left() + cols.name_x + 13.0, rect.center().y),
                                    vec2(26.0, 26.0),
                                );
                                paint_drive_file_icon(
                                    ui.painter(),
                                    icon_rect,
                                    &pal,
                                    is_dir,
                                    &f.name,
                                );
                                // 名称（12.5px，扩展名浅灰）
                                let name_x = rect.left() + cols.name_x + 35.0;
                                let (base, ext) = split_name_ext(&f.name);
                                let ext_g = ui.painter().layout_no_wrap(
                                    ext.to_string(),
                                    FontId::proportional(12.5),
                                    Color32::PLACEHOLDER,
                                );
                                let ext_w = if ext.is_empty() { 0.0 } else { ext_g.size().x };
                                let base_g = dtext_galley(
                                    ui,
                                    base,
                                    12.5,
                                    pal.text,
                                    false,
                                    (cols.name_max_w - 35.0 - ext_w).max(24.0),
                                );
                                let name_y = rect.center().y - base_g.size().y * 0.5;
                                ui.painter()
                                    .galley(pos2(name_x, name_y), base_g.clone(), pal.text);
                                let mut used_w = base_g.size().x;
                                if !ext.is_empty() {
                                    ui.painter().galley(
                                        pos2(name_x + used_w, name_y),
                                        ext_g,
                                        pal.muted,
                                    );
                                    used_w += ext_w;
                                }
                                // 进度 / 标签后缀（保留原有功能）
                                let progress = state.progress.get(&f.file_id).copied();
                                let pending = state.pending_open.contains_key(&f.file_id);
                                let suffix = if let Some((done, total)) = progress {
                                    let pct = total
                                        .filter(|t| *t > 0)
                                        .map(|t| done as f64 / t as f64 * 100.0)
                                        .unwrap_or(0.0);
                                    format!("  下载中 {pct:.0}%")
                                } else if pending {
                                    "  正在打开…".to_string()
                                } else {
                                    String::new()
                                };
                                let tag_suffix = state
                                    .file_tags
                                    .get(&f.file_id)
                                    .map(|tags| {
                                        let shown: Vec<String> =
                                            tags.iter().take(2).map(|t| format!("#{t}")).collect();
                                        if shown.is_empty() {
                                            String::new()
                                        } else {
                                            format!("  {}", shown.join(" "))
                                        }
                                    })
                                    .unwrap_or_default();
                                if !suffix.is_empty() || !tag_suffix.is_empty() {
                                    let text = format!("{suffix}{tag_suffix}");
                                    let col = if progress.is_some()
                                        || pending
                                        || tag_suffix.starts_with("  #")
                                    {
                                        pal.primary
                                    } else {
                                        pal.muted
                                    };
                                    ui.painter().text(
                                        pos2(name_x + used_w + 4.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &text,
                                        FontId::proportional(12.0),
                                        col,
                                    );
                                }
                            }

                            // 大小 / 修改时间
                            let size_text = if is_dir {
                                "–".to_string()
                            } else {
                                human_size(f.size)
                            };
                            paint_dtext(
                                ui.painter(),
                                pos2(rect.left() + cols.size_x, rect.center().y),
                                Align2::LEFT_CENTER,
                                &size_text,
                                12.0,
                                pal.secondary,
                                false,
                            );
                            paint_dtext(
                                ui.painter(),
                                pos2(rect.left() + cols.time_x, rect.center().y),
                                Align2::LEFT_CENTER,
                                &fmt_time(f.updated_at_ms),
                                12.0,
                                pal.secondary,
                                false,
                            );
                            // 状态胶囊
                            let cached = state.cached_ids.contains(&f.file_id);
                            drive_status_badge(
                                ui.painter(),
                                &pal,
                                rect.left() + cols.status_x,
                                rect.center().y,
                                is_dir,
                                cached,
                            );

                            // 操作列：四个带图标的文字按钮，右对齐
                            let acts = [
                                ("history", DIcon::History, false, "历史"),
                                ("download", DIcon::Download, false, "下载"),
                                ("rename", DIcon::Rename, false, "重命名"),
                                ("delete", DIcon::Delete, true, "删除"),
                            ];
                            let mut x_right = rect.left() + cols.act_right;
                            let mut clicked_act: Option<&str> = None;
                            for (key, icon, danger, label) in acts.iter().rev() {
                                let gal = ui.painter().layout_no_wrap(
                                    label.to_string(),
                                    FontId::proportional(11.5),
                                    Color32::PLACEHOLDER,
                                );
                                // 设计稿 .action-btn：高 24、padding 0 6、图标 11、gap 3、圆角 6。
                                let bw = if action_text {
                                    gal.size().x + 11.0 + 3.0 + 12.0
                                } else {
                                    23.0
                                };
                                let br = Rect::from_min_size(
                                    pos2(x_right - bw, rect.center().y - 12.0),
                                    vec2(bw, 24.0),
                                );
                                let bresp = ui.interact(
                                    br,
                                    ui.scope_id()
                                        .with(("cloud_row_act", f.file_id.as_str(), *key)),
                                    Sense::click(),
                                );
                                if bresp.hovered() {
                                    ui.painter().rect_filled(
                                        br,
                                        CornerRadius::same(6),
                                        if *danger {
                                            pal.danger_soft
                                        } else {
                                            pal.primary_soft
                                        },
                                    );
                                }
                                let fg = if bresp.hovered() {
                                    if *danger { pal.danger } else { pal.primary }
                                } else {
                                    pal.secondary
                                };
                                if action_text {
                                    let ir = Rect::from_min_size(
                                        pos2(br.left() + 6.0, br.center().y - 5.5),
                                        vec2(11.0, 11.0),
                                    );
                                    paint_dicon(ui.painter(), ir, *icon, fg, 2.0);
                                    ui.painter().galley(
                                        pos2(
                                            br.left() + 6.0 + 11.0 + 3.0,
                                            br.center().y - gal.size().y * 0.5,
                                        ),
                                        gal,
                                        fg,
                                    );
                                } else {
                                    let ir = Rect::from_center_size(br.center(), vec2(11.0, 11.0));
                                    paint_dicon(ui.painter(), ir, *icon, fg, 2.0);
                                }
                                let bresp = bresp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(match *key {
                                        "history" => "历史版本",
                                        "download" => "下载到本地",
                                        "rename" => "重命名",
                                        _ => "删除",
                                    });
                                if bresp.clicked() {
                                    clicked_act = Some(*key);
                                }
                                x_right = br.left() - 3.0;
                            }
                            if let Some(key) = clicked_act {
                                action_taken = true;
                                match key {
                                    "history" => {
                                        if is_dir {
                                            state.last_notice =
                                                Some(format!("「{}」暂无更早的历史版本", f.name));
                                        } else {
                                            version_req = Some((f.file_id.clone(), f.rev));
                                            state.open_history(&f.file_id, &f.name);
                                        }
                                    }
                                    "download" => {
                                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                            if is_dir {
                                                state.batch_download(&f.file_id, dir);
                                            } else {
                                                state.download_to(&f.file_id, dir);
                                            }
                                        }
                                    }
                                    "rename" => {
                                        if !can_operate {
                                            state.last_notice = Some(
                                                state
                                                    .is_read_only_notice()
                                                    .unwrap_or("云盘尚未就绪，请先完成初始化")
                                                    .to_string(),
                                            );
                                        } else {
                                            state.inline.rename =
                                                Some((f.file_id.clone(), f.name.clone()));
                                            state.inline.delete_confirm = None;
                                        }
                                    }
                                    _ => {
                                        if !can_operate {
                                            state.last_notice = Some(
                                                state
                                                    .is_read_only_notice()
                                                    .unwrap_or("云盘尚未就绪，请先完成初始化")
                                                    .to_string(),
                                            );
                                        } else {
                                            state.delete_dialog = Some(DeleteDialog {
                                                file_id: f.file_id.clone(),
                                                name: f.name.clone(),
                                                is_dir,
                                            });
                                        }
                                    }
                                }
                            }

                            // 行点击：目录进入 / 文件秒开；按住 ⌘/Ctrl（或 Shift）点击多选
                            if !action_taken && !row_disabled_click && row_resp.clicked() {
                                let multi = ui.input(|i| {
                                    i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift
                                });
                                if multi {
                                    state.toggle_batch_select(&f.file_id);
                                } else {
                                    state.clear_batch_selection();
                                    if is_dir {
                                        enter_id = Some(f.file_id.clone());
                                    } else {
                                        open_id = Some(f.file_id.clone());
                                    }
                                }
                            }
                            if !action_taken && !row_disabled_click && hovered {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                        }
                        // 行尾到列表底部之间的空白：右键也能弹出菜单
                        let used = ui.min_rect().height();
                        let remain = (scroll_h - used).max(0.0);
                        if remain > 1.0 {
                            let (_, blank) =
                                ui.allocate_exact_size(vec2(row_w, remain), Sense::click());
                            if blank.secondary_clicked() {
                                blank_menu_at = blank
                                    .interact_pointer_pos()
                                    .or_else(|| ui.ctx().pointer_latest_pos());
                            }
                        }
                    });
            }

            // ---- 卡片底部：排序提示 + 总数 / 占用 ----
            let (foot, _) = ui.allocate_exact_size(vec2(w, D_FOOT_H), Sense::hover());
            let fp = ui.painter().clone();
            fp.rect_filled(
                foot,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 11,
                    se: 11,
                },
                pal.foot_bg,
            );
            fp.line_segment(
                [foot.left_top(), foot.right_top()],
                Stroke::new(1.0, pal.border),
            );
            let hint = if state.cloud_view_grid {
                "网格视图 · 点击卡片打开文件"
            } else {
                "文件夹优先显示 · 点击表头可排序"
            };
            fp.text(
                pos2(foot.left() + D_PAD, foot.center().y),
                Align2::LEFT_CENTER,
                hint,
                FontId::proportional(11.0),
                pal.muted,
            );
            let total_count = filtered_count;
            let total_bytes: u64 = files.iter().map(|f| f.size).sum();
            let quota_info = state
                .quota
                .as_ref()
                .map(|q| (q.bytes_used, q.quota_bytes));
            let fmt_sec = |color: Color32, _strong: bool| TextFormat {
                font_id: FontId::proportional(11.0),
                color,
                ..Default::default()
            };
            let mut job = LayoutJob::default();
            job.append(&format!("{total_count}"), 0.0, fmt_sec(pal.secondary, true));
            job.append(" 项内容，占用 ", 0.0, fmt_sec(pal.muted, false));
            job.append(&human_size(total_bytes), 0.0, fmt_sec(pal.secondary, true));
            if let Some((used, cap)) = quota_info {
                job.append(" · 云端已用 ", 0.0, fmt_sec(pal.muted, false));
                match cap {
                    Some(limit) if limit > 0 => {
                        job.append(
                            &format!("{} / {}", human_size(used), human_size(limit)),
                            0.0,
                            fmt_sec(pal.secondary, true),
                        );
                    }
                    _ => {
                        job.append(&human_size(used), 0.0, fmt_sec(pal.secondary, true));
                    }
                }
            }
            let fg = fp.layout_job(job);
            fp.galley(
                pos2(
                    foot.right() - D_PAD - fg.size().x,
                    foot.center().y - fg.size().y * 0.5,
                ),
                fg,
                Color32::PLACEHOLDER,
            );

            // 拖拽移动落点
            if let Some(dest) = drag_drop_folder {
                if let Some(entry) = state.drag_entry.take() {
                    state.move_entry_to_folder(
                        &entry.file_id,
                        &entry.name,
                        entry.is_dir,
                        &entry.rel,
                        &dest,
                    );
                }
            } else if pointer_released {
                state.drag_entry = None;
            }
            if let Some(fid) = shortcut_remove {
                state.remove_shortcut(&fid);
            }
            if let Some((fid, is_dir, rel)) = shortcut_click {
                if is_dir {
                    state.enter_dir(rel);
                } else {
                    state.open_file(&fid);
                }
            }
            if let Some(id) = enter_id {
                if let Some(f) = files.iter().find(|f| f.file_id == id) {
                    state.enter_dir(f.rel_path());
                }
            }
            if let Some(id) = open_id {
                state.open_file(&id);
            }
            let _ = version_req;
        });

    // 空白处右键菜单
    let just_opened = blank_menu_at.is_some();
    if let Some(pos) = blank_menu_at {
        state.blank_menu = Some(pos);
        state.item_menu = None;
    }
    let has_clipboard = state.cloud_clipboard.is_some();
    if let Some(pos) = state.blank_menu {
        let (action, keep_open) =
            blank_context_menu(ui.ctx(), theme, pos, just_opened, has_clipboard);
        if !keep_open {
            state.blank_menu = None;
        }
        if let Some(action) = action {
            state.blank_menu = None;
            match action {
                BlankMenuAction::Paste => state.paste_clipboard(),
                BlankMenuAction::NewFile => {
                    state.cloud_view_grid = false;
                    state.inline.new_file = Some("未命名.md".to_string());
                    state.inline.new_file_fresh = true;
                    state.inline.new_folder = None;
                    state.inline.new_folder_fresh = false;
                }
                BlankMenuAction::UploadFile => {
                    if let Some(picked) = pick_upload_files(state) {
                        state.begin_upload_files(picked);
                    }
                }
                BlankMenuAction::UploadFolder => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        state.begin_upload_dir(dir);
                    }
                }
                BlankMenuAction::Refresh => {
                    state.refresh();
                }
            }
        }
    }

    // 条目右键菜单
    let just_opened_item = item_menu_at.is_some();
    if let Some(m) = item_menu_at {
        state.item_menu = Some(m);
        state.blank_menu = None;
    }
    if let Some(menu) = state.item_menu.clone() {
        let (action, keep_open) =
            item_context_menu(ui.ctx(), theme, &menu, just_opened_item, state.is_favorite(&menu.file_id));
        if !keep_open {
            state.item_menu = None;
        }
        if let Some(action) = action {
            state.item_menu = None;
            match action {
                ItemMenuAction::Copy => {
                    state.copy_to_clipboard(&menu.file_id, &menu.name, menu.is_dir);
                }
                ItemMenuAction::Rename => {
                    state.cloud_view_grid = false;
                    state.inline.rename = Some((menu.file_id.clone(), menu.name.clone()));
                    state.inline.delete_confirm = None;
                }
                ItemMenuAction::Share => {
                    let text = format!("{}（Markd 云盘 · {}）", menu.rel, state.active_name());
                    ui.ctx().copy_text(text.clone());
                    state.last_notice = Some(format!("已复制分享路径：{text}"));
                }
                ItemMenuAction::Open => {
                    if menu.is_dir {
                        state.enter_dir(menu.rel.clone());
                    } else {
                        state.open_file(&menu.file_id);
                    }
                }
                ItemMenuAction::Preview => {
                    state.preview_file(&menu.file_id, menu.rev, &menu.name);
                }
                ItemMenuAction::ExportHtml => {
                    export_cloud_file(&menu, ExportFormat::Html, state);
                }
                ItemMenuAction::ExportTxt => {
                    export_cloud_file(&menu, ExportFormat::Txt, state);
                }
                ItemMenuAction::Download => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        if menu.is_dir {
                            state.batch_download(&menu.file_id, dir);
                        } else {
                            state.download_to(&menu.file_id, dir);
                        }
                    }
                }
                ItemMenuAction::CopyLink => {
                    let link = format!(
                        "markd://cloud/{}/{}",
                        state.active_id(),
                        encode_link_path(&menu.rel)
                    );
                    ui.ctx().copy_text(link.clone());
                    state.last_notice = Some(format!("已复制链接：{link}"));
                }
                ItemMenuAction::OtherDevice => {
                    let link = format!(
                        "markd://cloud/{}/{}",
                        state.active_id(),
                        encode_link_path(&menu.rel)
                    );
                    state.last_notice = Some(format!(
                        "在其他设备打开 Markd 云盘，进入「{}」查看「{}」（{}）",
                        if state.cwd.is_empty() {
                            "根目录"
                        } else {
                            &state.cwd
                        },
                        menu.name,
                        link
                    ));
                }
                ItemMenuAction::History => {
                    state.open_history(&menu.file_id, &menu.name);
                }
                ItemMenuAction::Move => {
                    state.open_transfer_dialog(
                        TransferMode::Move,
                        &menu.file_id,
                        &menu.name,
                        menu.is_dir,
                    );
                }
                ItemMenuAction::CopyTo => {
                    state.open_transfer_dialog(
                        TransferMode::Copy,
                        &menu.file_id,
                        &menu.name,
                        menu.is_dir,
                    );
                }
                ItemMenuAction::AddToSync => {
                    if let Some(local) = rfd::FileDialog::new().pick_folder() {
                        let pid = state.active_id().to_string();
                        let cloud_root = if menu.is_dir {
                            menu.rel.clone()
                        } else {
                            menu.rel
                                .rsplit_once('/')
                                .map(|(p, _)| p.to_string())
                                .unwrap_or_default()
                        };
                        state.folder_add(pid, cloud_root, local.to_string_lossy().to_string());
                        state.last_notice = Some(format!("已添加到同步文件夹：{}", menu.name));
                    }
                }
                ItemMenuAction::ShortcutPin => {
                    state.add_shortcut(&menu.file_id, &menu.name, menu.is_dir, &menu.rel);
                }
                ItemMenuAction::ShortcutDesktop => {
                    match create_desktop_shortcut(&menu, state.active_id()) {
                        Ok(path) => {
                            state.last_notice =
                                Some(format!("已创建桌面快捷方式：{}", path.display()));
                        }
                        Err(e) => {
                            state.last_error = Some(format!("创建桌面快捷方式失败：{e}"));
                        }
                    }
                }
                ItemMenuAction::Tags => {
                    let draft = state
                        .file_tags
                        .get(&menu.file_id)
                        .map(|t| t.join(" "))
                        .unwrap_or_default();
                    state.tag_dialog = Some(TagDialog {
                        file_id: menu.file_id.clone(),
                        name: menu.name.clone(),
                        draft,
                    });
                }
                ItemMenuAction::Favorite => {
                    state.toggle_favorite(&menu.file_id, &menu.name);
                }
                ItemMenuAction::Delete => {
                    state.delete_dialog = Some(DeleteDialog {
                        file_id: menu.file_id.clone(),
                        name: menu.name.clone(),
                        is_dir: menu.is_dir,
                    });
                }
            }
        }
    }

    // 版本预览浮层（保留原有行为）
    if let Some((fid, rev, text)) = state.version_preview.clone() {
        let _ = fid;
        let mut open = true;
        let title = state
            .preview_title
            .clone()
            .unwrap_or_else(|| format!("历史版本 r{rev}"));
        egui::Window::new(title)
            .id(egui::Id::unique("cloud_version_preview"))
            .open(&mut open)
            .default_width(520.0)
            .default_height(360.0)
            .collapsible(false)
            .show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&text).monospace().size(12.5)).wrap());
                });
            });
        if !open {
            state.version_preview = None;
            state.preview_title = None;
        }
    }
}

/// 卡片内空态 / 加载态（列表 / 网格共用）。
fn drive_empty_state(
    ui: &mut Ui,
    pal: &DrivePal,
    loading: bool,
    folder_empty: bool,
    search_active: bool,
    body_h: f32,
    in_list: bool,
    state: &mut CloudUiState,
    can_operate: bool,
    blank_menu_at: &mut Option<Pos2>,
) {
    let w = ui.available_width();
    let h = if in_list {
        (body_h - 4.0).max(200.0)
    } else {
        (body_h - 4.0).max(200.0)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let painter = ui.painter().clone();
    let cy = rect.top() + (h * 0.36).min(150.0);
    if loading {
        let sc = pos2(rect.center().x, cy);
        painter.circle_stroke(sc, 11.0, Stroke::new(2.0, pal.border_strong));
        let t = ui.input(|i| i.time) as f32;
        let start = t * 3.2;
        let mut pts = Vec::new();
        for i in 0..=18 {
            let a = start + std::f32::consts::TAU * 0.72 * i as f32 / 18.0;
            pts.push(pos2(sc.x + a.cos() * 11.0, sc.y + a.sin() * 11.0));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(2.0, pal.primary)));
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 38.0),
            Align2::CENTER_CENTER,
            "正在加载…",
            13.0,
            pal.muted,
            false,
        );
        return;
    }
    if folder_empty && !search_active {
        let ir = Rect::from_center_size(pos2(rect.center().x, cy), vec2(54.0, 54.0));
        let chip = ir.expand(12.0);
        painter.rect_filled(chip, CornerRadius::same(16), pal.primary_soft);
        paint_dicon(&painter, ir, DIcon::Folder, pal.primary, 1.6);
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 58.0),
            Align2::CENTER_CENTER,
            "这个文件夹还是空的",
            15.0,
            pal.text,
            true,
        );
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 82.0),
            Align2::CENTER_CENTER,
            "把本地 Markdown 上传到云盘，或点击上方按钮开始",
            12.5,
            pal.muted,
            false,
        );
        let _ = can_operate;
        let _ = state;
    } else {
        let ir = Rect::from_center_size(pos2(rect.center().x, cy), vec2(28.0, 28.0));
        paint_dicon(
            &painter,
            ir,
            DIcon::Search,
            alpha(pal.muted, 128),
            2.0,
        );
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 30.0),
            Align2::CENTER_CENTER,
            "没有找到匹配的文件",
            12.5,
            pal.muted,
            false,
        );
    }
    if resp.secondary_clicked() {
        *blank_menu_at = resp
            .interact_pointer_pos()
            .or_else(|| ui.ctx().pointer_latest_pos());
    }
}

fn cloud_dir_hint(state: &CloudUiState) -> String {
    if state.is_official_active() {
        format!("官方云盘 · 账号独立目录 · 设备 {}", state.device_id())
    } else {
        match state
            .providers
            .iter()
            .find(|(c, _)| c.id == state.active_id())
        {
            Some((cfg, _)) => {
                let (prefix, user_dir) = cfg.prefix_parts();
                match &cfg.kind {
                    markd_core_cloud::ProviderKind::LocalDir { root, .. } => {
                        format!(
                            "{}/{}/users/{}/notes",
                            root.trim_end_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::WebDav { endpoint, root, .. } => {
                        format!(
                            "{}/{}/{}/users/{}/notes",
                            endpoint.trim_end_matches('/'),
                            root.trim_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::S3 {
                        endpoint, bucket, ..
                    } => {
                        format!("s3://{bucket}/{prefix}/users/{user_dir}/notes  ({endpoint})")
                    }
                    markd_core_cloud::ProviderKind::Sftp { endpoint, root, .. } => {
                        format!(
                            "{}/{}/{}/users/{}/notes",
                            endpoint,
                            root.trim_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::Official { .. } => String::new(),
                }
            }
            None => String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// 云功能设置弹窗（文档云同步 / 同步文件夹）
// 视觉按设计稿 cloud-settings.html 1:1 还原：浅色主题取设计稿色值，深色主题沿用同结构暗色映射。
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct CsPal {
    panel: Color32,
    header_bg: Color32,
    surface: Color32,
    surface_soft: Color32,
    muted: Color32,
    border: Color32,
    border_strong: Color32,
    text: Color32,
    secondary: Color32,
    muted_text: Color32,
    placeholder: Color32,
    brand: Color32,
    brand_deep: Color32,
    brand_soft: Color32,
    brand_border: Color32,
    success: Color32,
    success_deep: Color32,
    input_bg: Color32,
    banner_bg: Color32,
    banner_border: Color32,
    linked_bg: Color32,
    linked_border: Color32,
    dest_bg: Color32,
    dest_border: Color32,
    code_bg: Color32,
    danger: Color32,
    on_brand: Color32,
}

impl CsPal {
    fn new(theme: &Theme) -> Self {
        if is_dark(theme) {
            Self {
                panel: Color32::from_rgb(24, 27, 37),
                header_bg: Color32::from_rgb(28, 32, 43),
                surface: Color32::from_rgb(31, 35, 47),
                surface_soft: Color32::from_rgb(37, 42, 55),
                muted: Color32::from_rgb(43, 49, 64),
                border: Color32::from_rgb(52, 59, 76),
                border_strong: Color32::from_rgb(66, 75, 96),
                text: Color32::from_rgb(237, 242, 250),
                secondary: Color32::from_rgb(176, 187, 207),
                muted_text: Color32::from_rgb(118, 131, 154),
                placeholder: Color32::from_rgb(98, 110, 132),
                brand: Color32::from_rgb(96, 165, 250),
                brand_deep: Color32::from_rgb(147, 197, 253),
                brand_soft: Color32::from_rgba_unmultiplied(59, 130, 246, 44),
                brand_border: Color32::from_rgba_unmultiplied(96, 165, 250, 92),
                success: Color32::from_rgb(16, 185, 129),
                success_deep: Color32::from_rgb(52, 211, 153),
                input_bg: Color32::from_rgb(34, 38, 51),
                banner_bg: Color32::from_rgb(34, 39, 52),
                banner_border: Color32::from_rgb(50, 57, 74),
                linked_bg: Color32::from_rgb(28, 44, 54),
                linked_border: Color32::from_rgb(44, 78, 88),
                dest_bg: Color32::from_rgb(31, 41, 58),
                dest_border: Color32::from_rgb(48, 65, 92),
                code_bg: Color32::from_rgb(43, 49, 64),
                danger: Color32::from_rgb(248, 113, 113),
                on_brand: Color32::WHITE,
            }
        } else {
            Self {
                panel: Color32::from_rgba_unmultiplied(255, 255, 255, 247),
                header_bg: Color32::from_rgb(252, 253, 255),
                surface: Color32::WHITE,
                surface_soft: Color32::from_rgb(248, 250, 252),
                muted: Color32::from_rgb(241, 245, 249),
                border: Color32::from_rgb(231, 236, 244),
                border_strong: Color32::from_rgb(219, 227, 239),
                text: Color32::from_rgb(15, 23, 42),
                secondary: Color32::from_rgb(71, 85, 105),
                muted_text: Color32::from_rgb(148, 163, 184),
                placeholder: Color32::from_rgb(174, 185, 201),
                brand: Color32::from_rgb(59, 130, 246),
                brand_deep: Color32::from_rgb(37, 99, 235),
                brand_soft: Color32::from_rgb(239, 246, 255),
                brand_border: Color32::from_rgb(219, 234, 254),
                success: Color32::from_rgb(16, 185, 129),
                success_deep: Color32::from_rgb(5, 150, 105),
                input_bg: Color32::from_rgb(251, 253, 255),
                banner_bg: Color32::from_rgb(247, 249, 252),
                banner_border: Color32::from_rgb(236, 240, 246),
                linked_bg: Color32::from_rgb(242, 251, 252),
                linked_border: Color32::from_rgb(219, 238, 254),
                dest_bg: Color32::from_rgb(246, 250, 254),
                dest_border: Color32::from_rgb(232, 240, 250),
                code_bg: Color32::from_rgb(241, 245, 249),
                danger: Color32::from_rgb(220, 38, 38),
                on_brand: Color32::WHITE,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CsBtnKind {
    Primary,
    Outline,
    BrandOutline,
    Text,
    DangerText,
    DangerSoft,
}

fn cs_text_galley(
    ui: &Ui,
    text: &str,
    size: f32,
    color: Color32,
    strong: bool,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat {
            font_id: FontId::proportional(size),
            color: if strong { Color32::PLACEHOLDER } else { color },
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: 2000.0,
        max_rows: 1,
        break_anywhere: false,
        overflow_character: None,
    };
    let _ = strong;
    ui.painter().layout_job(job)
}

fn cs_label(ui: &mut Ui, text: &str, size: f32, color: Color32, strong: bool) {
    let g = cs_text_galley(ui, text, size, color, strong);
    let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g.clone(), color);
    if strong {
        // egui 没有独立字重，轻微重描模拟设计稿的 600+ 字重
        ui.painter()
            .galley(rect.min + vec2(0.35, 0.0), g, color.gamma_multiply(0.9));
    }
}

fn cs_wrapped(ui: &mut Ui, _pal: &CsPal, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).wrap());
}

fn cs_divider(ui: &mut Ui, pal: &CsPal, top: f32, bottom: f32) {
    ui.add_space(top);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal.border);
    ui.add_space(bottom);
}

fn cs_card<R>(ui: &mut Ui, pal: &CsPal, add: impl FnOnce(&mut Ui) -> R) -> R {
    let shadow = if pal.text.r() > 200 {
        Color32::from_rgba_unmultiplied(15, 23, 42, 10)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 40)
    };
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(18)
        .inner_margin(Margin {
            left: 20,
            right: 20,
            top: 19,
            bottom: 18,
        })
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: shadow,
        })
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(0.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            add(ui)
        })
        .inner
}

fn cs_badge(ui: &mut Ui, pal: &CsPal, text: &str) {
    let g = cs_text_galley(ui, text, 10.5, pal.brand_deep, true);
    let w = g.size().x + 16.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), pal.brand_soft);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, pal.brand_border),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - g.size().y * 0.5),
        g,
        pal.brand_deep,
    );
}

fn cs_tag(ui: &mut Ui, pal: &CsPal, text: &str, color: Color32) {
    let g = cs_text_galley(ui, text, 10.5, color, true);
    let w = g.size().x + 16.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    let bg = alpha(color, if pal.text.r() > 200 { 24 } else { 42 });
    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, alpha(color, 70)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - g.size().y * 0.5),
        g,
        color,
    );
}

fn cs_switch(ui: &mut Ui, pal: &CsPal, id: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    let t = ui.ctx().animate_value_with_time(
        ui.make_persistent_id(("cs_switch_anim", id)),
        if on { 1.0 } else { 0.0 },
        0.22,
    );
    let off_bg = if pal.text.r() > 200 {
        Color32::from_rgb(223, 229, 238)
    } else {
        Color32::from_rgb(62, 68, 84)
    };
    let bg = mix(off_bg, pal.success, t);
    ui.painter().rect_filled(rect, CornerRadius::same(13), bg);
    if t > 0.05 {
        let glow = alpha(pal.success, (t * 34.0) as u8);
        ui.painter().rect_filled(
            rect.expand(1.5),
            CornerRadius::same(14),
            alpha(pal.success, (t * 14.0) as u8),
        );
        let _ = glow;
    }
    let knob_x = rect.left() + 13.0 + t * 20.0;
    let center = pos2(knob_x, rect.center().y);
    ui.painter().circle_filled(
        center + vec2(0.0, 1.0),
        10.0,
        Color32::from_rgba_unmultiplied(15, 23, 42, 42),
    );
    ui.painter().circle_filled(center, 10.0, Color32::WHITE);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn cs_button(ui: &mut Ui, pal: &CsPal, text: &str, kind: CsBtnKind, height: f32) -> Response {
    let enabled = ui.is_enabled();
    let font_size = if height <= 28.0 { 11.0 } else { 12.5 };
    let strong = !matches!(kind, CsBtnKind::Text | CsBtnKind::DangerText);
    let g = cs_text_galley(ui, text, font_size, pal.text, strong);
    let pad_x = match kind {
        CsBtnKind::Text | CsBtnKind::DangerText if height <= 28.0 => 8.0,
        CsBtnKind::Text | CsBtnKind::DangerText => 10.0,
        CsBtnKind::BrandOutline if height <= 28.0 => 10.0,
        _ => 14.0,
    };
    let w = g.size().x + pad_x * 2.0;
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
    let radius = CornerRadius::same(9);

    let (fill, stroke, fg) = match kind {
        CsBtnKind::Primary => {
            if !enabled {
                let fill = if pal.text.r() > 200 {
                    Color32::from_rgb(219, 234, 254)
                } else {
                    Color32::from_rgb(48, 60, 84)
                };
                let fg = if pal.text.r() > 200 {
                    Color32::from_rgb(147, 192, 245)
                } else {
                    Color32::from_rgb(102, 126, 160)
                };
                (fill, Stroke::NONE, fg)
            } else {
                let base = if down {
                    mix(pal.brand, Color32::BLACK, 0.12)
                } else if hovered {
                    mix(pal.brand, Color32::WHITE, 0.10)
                } else {
                    pal.brand
                };
                (base, Stroke::NONE, pal.on_brand)
            }
        }
        CsBtnKind::Outline => {
            let base = if down {
                pal.muted
            } else if hovered {
                if pal.text.r() > 200 {
                    Color32::from_rgb(246, 249, 255)
                } else {
                    pal.surface_soft
                }
            } else {
                pal.input_bg
            };
            let stroke = if hovered && pal.text.r() > 200 {
                Color32::from_rgb(191, 208, 234)
            } else {
                pal.border_strong
            };
            (base, Stroke::new(1.0, stroke), pal.text)
        }
        CsBtnKind::BrandOutline => {
            let base = if down {
                pal.brand_soft
            } else if hovered {
                pal.brand_soft
            } else {
                pal.surface
            };
            let stroke = if hovered && pal.text.r() > 200 {
                Color32::from_rgb(157, 199, 248)
            } else if pal.text.r() > 200 {
                Color32::from_rgb(207, 228, 251)
            } else {
                pal.brand_border
            };
            (base, Stroke::new(1.0, stroke), pal.brand_deep)
        }
        CsBtnKind::Text => {
            let base = if hovered {
                pal.muted
            } else {
                Color32::TRANSPARENT
            };
            let fg = if hovered {
                pal.secondary
            } else {
                pal.muted_text
            };
            (base, Stroke::NONE, fg)
        }
        CsBtnKind::DangerText => {
            let base = if hovered {
                alpha(pal.danger, if pal.text.r() > 200 { 18 } else { 34 })
            } else {
                Color32::TRANSPARENT
            };
            let fg = if hovered { pal.danger } else { pal.muted_text };
            (base, Stroke::NONE, fg)
        }
        CsBtnKind::DangerSoft => {
            let base = alpha(pal.danger, if hovered { 32 } else { 20 });
            (base, Stroke::new(1.0, alpha(pal.danger, 70)), pal.danger)
        }
    };
    if ui.is_rect_visible(rect) {
        if fill.a() > 0 {
            ui.painter().rect_filled(rect, radius, fill);
        }
        if stroke != Stroke::NONE {
            ui.painter()
                .rect_stroke(rect, radius, stroke, StrokeKind::Inside);
        }
        let pos = pos2(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        );
        ui.painter().galley(pos, g.clone(), fg);
        if strong {
            ui.painter()
                .galley(pos + vec2(0.3, 0.0), g, fg.gamma_multiply(0.9));
        }
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn cs_icon_button(ui: &mut Ui, pal: &CsPal, size: f32, close: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), pal.muted);
    }
    let col = if resp.hovered() {
        pal.secondary
    } else {
        pal.muted_text
    };
    let c = rect.center();
    if close {
        let stroke = Stroke::new(1.8, col);
        ui.painter()
            .line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
        ui.painter()
            .line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], stroke);
    } else {
        let stroke = Stroke::new(1.8, col);
        ui.painter()
            .line_segment([pos2(c.x - 4.5, c.y - 2.3), pos2(c.x, c.y + 2.5)], stroke);
        ui.painter()
            .line_segment([pos2(c.x, c.y + 2.5), pos2(c.x + 4.5, c.y - 2.3)], stroke);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn cs_dropdown(
    ui: &mut Ui,
    pal: &CsPal,
    current: &str,
    trigger_w: f32,
    height: f32,
    items: &[String],
) -> Option<usize> {
    let (rect, resp) = ui.allocate_exact_size(vec2(trigger_w, height), Sense::click());
    let hovered = resp.hovered();
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(9), pal.input_bg);
        let stroke = if hovered && pal.text.r() > 200 {
            Color32::from_rgb(191, 208, 234)
        } else {
            pal.border_strong
        };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        let g = ellipsis_galley(ui, current, 12.0, pal.text, (trigger_w - 38.0).max(20.0));
        ui.painter().galley(
            pos2(rect.left() + 12.0, rect.center().y - g.size().y * 0.5),
            g,
            pal.text,
        );
        let ax = rect.right() - 17.0;
        let ay = rect.center().y;
        let stroke = Stroke::new(1.8, pal.muted_text);
        ui.painter()
            .line_segment([pos2(ax - 4.0, ay - 2.0), pos2(ax, ay + 2.2)], stroke);
        ui.painter()
            .line_segment([pos2(ax, ay + 2.2), pos2(ax + 4.0, ay - 2.0)], stroke);
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let mut chosen = None;
    let popup_w = trigger_w.max(138.0);
    egui::Popup::menu(&resp)
        .gap(8.0)
        .width(popup_w)
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(
                    1.0,
                    if pal.text.r() > 200 {
                        Color32::from_rgba_unmultiplied(222, 231, 244, 242)
                    } else {
                        pal.border_strong
                    },
                ))
                .corner_radius(14)
                .inner_margin(Margin::same(6))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(
                        15,
                        23,
                        42,
                        if pal.text.r() > 200 { 42 } else { 90 },
                    ),
                }),
        )
        .show(|ui| {
            ui.set_width(popup_w - 12.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            for (i, item) in items.iter().enumerate() {
                let (ir, iresp) =
                    ui.allocate_exact_size(vec2(popup_w - 12.0, 33.0), Sense::click());
                let selected = item == current;
                let hovered = iresp.hovered();
                if selected {
                    ui.painter()
                        .rect_filled(ir, CornerRadius::same(9), pal.brand_soft);
                    ui.painter().rect_stroke(
                        ir,
                        CornerRadius::same(9),
                        Stroke::new(1.0, pal.brand_border),
                        StrokeKind::Inside,
                    );
                } else if hovered {
                    ui.painter()
                        .rect_filled(ir, CornerRadius::same(9), pal.muted);
                }
                let color = if selected {
                    pal.brand_deep
                } else if hovered {
                    pal.text
                } else {
                    pal.secondary
                };
                let g = ellipsis_galley(ui, item, 12.5, color, popup_w - 36.0);
                ui.painter().galley(
                    pos2(ir.left() + 12.0, ir.center().y - g.size().y * 0.5),
                    g,
                    color,
                );
                if iresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    chosen = Some(i);
                    ui.close();
                }
            }
        });
    chosen
}

fn cs_input(
    ui: &mut Ui,
    pal: &CsPal,
    value: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    mono: bool,
) -> Response {
    let (rect, outer) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let inner = Rect::from_min_max(
        pos2(rect.left() + 11.0, rect.top() + 1.0),
        pos2(rect.right() - 11.0, rect.bottom() - 1.0),
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), pal.input_bg);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.style_mut().visuals.weak_text_color = Some(pal.placeholder);
    let font = if mono {
        FontId::monospace(11.5)
    } else {
        FontId::proportional(12.5)
    };
    let resp = child.add(
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::NONE)
            .margin(Margin::same(0))
            .font(font)
            .text_color(pal.text)
            .min_size(vec2(inner.width(), inner.height()))
            .align(Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY)
            .hint_text(RichText::new(hint).size(12.0).color(pal.placeholder)),
    );
    let focused = resp.has_focus();
    let border = if focused {
        pal.brand
    } else if outer.hovered() {
        if pal.text.r() > 200 {
            Color32::from_rgb(198, 213, 235)
        } else {
            pal.border_strong
        }
    } else {
        pal.border_strong
    };
    if focused {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(11),
            Stroke::new(1.5, alpha(pal.brand, 36)),
            StrokeKind::Outside,
        );
    }
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    if outer.clicked() {
        resp.request_focus();
    }
    resp
}

fn cs_segmented(ui: &mut Ui, pal: &CsPal, selected: &mut usize, options: &[&str]) -> bool {
    let size = 12.0;
    let widths: Vec<f32> = options
        .iter()
        .map(|t| cs_text_galley(ui, t, size, pal.text, false).size().x + 26.0)
        .collect();
    let track_w = widths.iter().sum::<f32>() + 8.0;
    let h = 29.0;
    let (track, _) = ui.allocate_exact_size(vec2(track_w, h), Sense::hover());
    ui.painter()
        .rect_filled(track, CornerRadius::same(11), pal.muted);
    ui.painter().rect_stroke(
        track,
        CornerRadius::same(11),
        Stroke::new(1.0, pal.border),
        StrokeKind::Inside,
    );
    let mut changed = false;
    let mut x = track.left() + 3.0;
    for (i, (_opt, w)) in options.iter().zip(widths.iter()).enumerate() {
        let r = Rect::from_min_size(pos2(x, track.top() + 3.0), vec2(*w, h - 6.0));
        let resp = ui
            .interact(r, ui.scope_id().with(("cs_seg", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        x += *w;
    }
    // 绘制选中指示（覆盖在轨道上、文字下面）
    let mut ind_x = track.left() + 3.0;
    for (i, w) in widths.iter().enumerate() {
        if i == *selected {
            let r = Rect::from_min_size(pos2(ind_x, track.top() + 3.0), vec2(*w, h - 6.0));
            ui.painter().rect_filled(
                r.translate(vec2(0.0, 1.0)),
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(15, 23, 42, 18),
            );
            ui.painter()
                .rect_filled(r, CornerRadius::same(8), pal.surface);
            break;
        }
        ind_x += *w;
    }
    let mut tx = track.left() + 3.0;
    for (i, (opt, w)) in options.iter().zip(widths.iter()).enumerate() {
        let r = Rect::from_min_size(pos2(tx, track.top() + 3.0), vec2(*w, h - 6.0));
        let on = i == *selected;
        let color = if on { pal.text } else { pal.muted_text };
        let g = cs_text_galley(ui, opt, size, color, on);
        ui.painter().galley(
            pos2(
                r.center().x - g.size().x * 0.5,
                r.center().y - g.size().y * 0.5,
            ),
            g,
            color,
        );
        tx += *w;
    }
    changed
}

fn cs_code_chip(ui: &mut Ui, pal: &CsPal, text: &str) {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::monospace(10.5), pal.secondary);
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 10.0, g.size().y + 3.0), Sense::hover());
    ui.painter()
        .rect_filled(r, CornerRadius::same(5), pal.code_bg);
    ui.painter().galley(
        pos2(r.left() + 5.0, r.center().y - g.size().y * 0.5),
        g,
        pal.secondary,
    );
}

fn paint_cloud_up_icon(ui: &Ui, icons: &mut IconCache, rect: Rect, color: Color32, size: f32) {
    icons.paint_ui(ui, rect, "arch:cloud", size, color);
}

fn cs_info_icon(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
    let c = pos2(r.center().x, r.top() + 9.0);
    ui.painter().circle_stroke(c, 6.0, Stroke::new(1.4, color));
    ui.painter().line_segment(
        [c + vec2(0.0, -2.0), c + vec2(0.0, 2.5)],
        Stroke::new(1.5, color),
    );
    ui.painter().circle_filled(c + vec2(0.0, -4.0), 0.9, color);
}

/// 云功能设置弹窗：按 cloud-settings.html 设计稿还原的文档云同步 + 同步文件夹面板。
fn cloud_settings_window(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    const WIN_W: f32 = 560.0;
    let pal = CsPal::new(theme);
    let mut close = false;
    let shadow_color = if is_dark(theme) {
        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
    } else {
        Color32::from_rgba_unmultiplied(37, 99, 235, 46)
    };
    let win_frame = egui::Frame::new()
        .fill(pal.panel)
        .stroke(Stroke::new(
            1.0,
            if is_dark(theme) {
                pal.border_strong
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 242)
            },
        ))
        .corner_radius(24.0)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: shadow_color,
        });
    egui::Window::new("cloud_feature_settings")
        .id(egui::Id::unique("cloud_feature_settings"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(win_frame)
        .default_width(WIN_W)
        .show(ctx, |ui| {
            ui.set_width(WIN_W);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // ── Header ──
            egui::Frame::new()
                .fill(pal.header_bg)
                .inner_margin(Margin {
                    left: 24,
                    right: 24,
                    top: 20,
                    bottom: 20,
                })
                .show(ui, |ui| {
                    ui.set_width(WIN_W - 48.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (brand_rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        ui.painter().rect_filled(brand_rect, CornerRadius::same(12), pal.brand);
                        if !is_dark(theme) {
                            // 顶部高光，接近设计稿的斜向渐变
                            ui.painter().rect_filled(
                                Rect::from_min_size(brand_rect.min + vec2(1.0, 1.0), vec2(38.0, 16.0)),
                                CornerRadius::same(11),
                                Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                            );
                        }
                        paint_cloud_up_icon(ui, icons, brand_rect.shrink(9.0), Color32::WHITE, 22.0);
                        // 云朵里的上传小箭头
                        let c = brand_rect.center();
                        let arrow = Stroke::new(1.7, Color32::WHITE);
                        ui.painter().line_segment([c + vec2(0.0, 4.5), c + vec2(0.0, -1.0)], arrow);
                        ui.painter().line_segment([c + vec2(-2.8, 1.5), c + vec2(0.0, -1.3)], arrow);
                        ui.painter().line_segment([c + vec2(2.8, 1.5), c + vec2(0.0, -1.3)], arrow);
                        ui.add_space(13.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            cs_label(ui, "云功能设置", 17.0, pal.text, true);
                            cs_label(ui, "管理文档同步与本地目录", 11.5, pal.muted_text, false);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cs_icon_button(ui, &pal, 32.0, true).clicked() {
                                close = true;
                            }
                        });
                    });
                });
            // Header 底部细分隔线
            {
                let (r, _) = ui.allocate_exact_size(vec2(WIN_W, 1.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, pal.border);
            }

            // ── Body（内容过高时内部滚动，避免超出窗口）──
            let max_body_h = (ctx.content_rect().height() - 150.0).max(360.0);
            egui::ScrollArea::vertical()
                .max_height(max_body_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(WIN_W);
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 24,
                            right: 24,
                            top: 20,
                            bottom: 22,
                        })
                        .show(ui, |ui| {
                            ui.set_width(WIN_W - 48.0);
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            doc_sync_card(ui, &pal, icons, state);
                            ui.add_space(14.0);
                            folder_sync_card(ui, &pal, icons, state);
                            ui.add_space(12.0);
                            // 底部说明
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                cs_info_icon(ui, pal.muted_text);
                                let text_w = ui.available_width();
                                ui.allocate_ui_with_layout(
                                    vec2(text_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.set_width(text_w);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            cs_label(ui, "双向同步：本地删除会同步删除云端文件；云端删除会把本地文件移入本机回收站（", 11.0, pal.muted_text, false);
                                            cs_code_chip(ui, &pal, "~/.markd/cloud/trash/folder-sync/");
                                            cs_label(ui, "），可随时找回。", 11.0, pal.muted_text, false);
                                        });
                                    },
                                );
                            });
                        });
                });
        });
    if close {
        state.folder_panel_open = false;
    }
}

/// 区块 1：文档云同步（设计稿 Card 1）。
fn doc_sync_card(ui: &mut Ui, pal: &CsPal, _icons: &mut IconCache, state: &mut CloudUiState) {
    cs_card(ui, pal, |ui| {
        let cur_on = state.doc_sync_enabled;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            cs_label(ui, "文档云同步", 15.0, pal.text, true);
            ui.add_space(8.0);
            cs_badge(ui, pal, "自动上云");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if cs_switch(ui, pal, "doc_sync", cur_on) {
                    state.set_doc_sync(!cur_on);
                }
                ui.add_space(9.0);
                let label = if cur_on { "已开启" } else { "未开启" };
                let color = if cur_on {
                    pal.success_deep
                } else {
                    pal.muted_text
                };
                cs_label(ui, label, 11.5, color, true);
            });
        });
        ui.add_space(9.0);
        cs_wrapped(
            ui,
            pal,
            "本地打开的文档按间隔静默上传；云端文档保存即同步；点标签页小云可立即手动上传。",
            12.5,
            pal.secondary,
        );
        cs_divider(ui, pal, 17.0, 15.0);

        // 自动同步间隔
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 42.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    cs_label(ui, "自动同步间隔", 12.5, pal.secondary, false);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let cur = state.doc_sync_interval_secs;
                        let opts = vec![
                            "30 秒".to_string(),
                            "1 分钟".to_string(),
                            "5 分钟".to_string(),
                            "15 分钟".to_string(),
                        ];
                        let idx = match cur {
                            0..=45 => 0,
                            46..=90 => 1,
                            91..=450 => 2,
                            _ => 3,
                        };
                        if let Some(picked) = cs_dropdown(ui, pal, &opts[idx], 92.0, 31.0, &opts) {
                            let secs = [30u64, 60, 300, 900][picked];
                            if secs != cur {
                                state.set_doc_sync_interval(secs);
                            }
                        }
                    });
                },
            );
        });

        // 默认同步目录（设计稿分段控件；选「新文档首次同步」时可展开自定义云端目录）
        let mut selected = if state.doc_sync_custom_segment { 1 } else { 0 };
        let old_selected = selected;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 42.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    cs_label(ui, "默认同步目录", 12.5, pal.secondary, false);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        cs_segmented(ui, pal, &mut selected, &["本地文档", "新文档首次同步"]);
                    });
                },
            );
        });
        if selected != old_selected {
            state.doc_sync_custom_segment = selected == 1;
            if selected == 0 {
                if state.doc_sync_folder != "本地文档" {
                    state.doc_sync_folder = "本地文档".to_string();
                    state.mark_doc_sync_folder_changed();
                }
            }
        }
        if state.doc_sync_custom_segment {
            ui.add_space(2.0);
            let full_w = ui.available_width();
            let resp = cs_input(
                ui,
                pal,
                &mut state.doc_sync_folder,
                "云端目录，例如：笔记/项目（留空 = 云盘根目录）",
                full_w,
                31.0,
                false,
            );
            if resp.changed() {
                state.mark_doc_sync_folder_changed();
            } else if resp.lost_focus() {
                state.mark_doc_sync_folder_changed();
            }
            ui.add_space(4.0);
        }
        cs_divider(ui, pal, 17.0, 15.0);

        // 上传目标条
        egui::Frame::new()
            .fill(pal.dest_bg)
            .stroke(Stroke::new(1.0, pal.dest_border))
            .corner_radius(12)
            .inner_margin(Margin::symmetric(13, 10))
            .show(ui, |ui| {
                ui.set_width((ui.available_width()).max(0.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 9.0;
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, CornerRadius::same(8), pal.surface);
                    paint_cloud_up_icon(ui, _icons, icon_rect.shrink(6.0), pal.brand, 15.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        cs_label(ui, "上传到", 12.0, pal.muted_text, false);
                        cs_label(ui, &state.active_name(), 12.0, pal.text, true);
                        cs_label(ui, "/ 我的设备", 12.0, pal.muted_text, false);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let dev = state.device_id();
                        let short: String = dev.chars().take(8).collect();
                        let label = format!("设备 {short}");
                        let g = ui.painter().layout_no_wrap(
                            label,
                            FontId::monospace(10.5),
                            pal.muted_text,
                        );
                        let (r, _) = ui.allocate_exact_size(
                            vec2(g.size().x + 16.0, g.size().y + 8.0),
                            Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(r, CornerRadius::same(7), pal.surface);
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(7),
                            Stroke::new(1.0, pal.border),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            pos2(r.left() + 8.0, r.center().y - g.size().y * 0.5),
                            g,
                            pal.muted_text,
                        );
                    });
                });
            });
    });
}

/// 区块 2：同步文件夹（设计稿 Card 2 + 现有文件夹关联管理）。
fn folder_sync_card(ui: &mut Ui, pal: &CsPal, icons: &mut IconCache, state: &mut CloudUiState) {
    let links = state.folder_links.clone();
    let enabled_count = links.iter().filter(|l| l.link.enabled).count();
    let total = links.len();
    let any_enabled = enabled_count > 0;

    cs_card(ui, pal, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            cs_label(ui, "同步文件夹", 15.0, pal.text, true);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if cs_icon_button(ui, pal, 26.0, false).clicked() {
                    state.folder_section_open = !state.folder_section_open;
                }
                ui.add_space(10.0);
                let mut on = any_enabled;
                if cs_switch(ui, pal, "folder_sync", on) {
                    on = !on;
                    if total == 0 {
                        state.folder_section_open = true;
                    } else {
                        for item in &links {
                            if item.link.enabled != on {
                                state.folder_set_enabled(&item.link.id, on);
                            }
                        }
                    }
                }
                ui.add_space(9.0);
                let (status, color) = if total == 0 {
                    ("未开启".to_string(), pal.muted_text)
                } else if any_enabled {
                    ("已开启".to_string(), pal.success_deep)
                } else {
                    ("已暂停".to_string(), pal.muted_text)
                };
                cs_label(ui, &status, 11.5, color, true);
            });
        });
        ui.add_space(9.0);
        cs_wrapped(
            ui,
            pal,
            "指定一个本地文件夹，与云端目录保持双向同步；本地增删会同步到云端，云端改动也会同步回本地。",
            12.5,
            pal.secondary,
        );
        ui.add_space(14.0);

        // 状态横幅
        let linked = total > 0;
        let status_bg = if linked { pal.linked_bg } else { pal.banner_bg };
        let status_border = if linked {
            pal.linked_border
        } else {
            pal.banner_border
        };
        let mut sync_all_clicked = false;
        egui::Frame::new()
            .fill(status_bg)
            .stroke(Stroke::new(1.0, status_border))
            .corner_radius(12)
            .inner_margin(Margin::symmetric(13, 11))
            .show(ui, |ui| {
                ui.set_width((ui.available_width()).max(0.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, CornerRadius::same(8), pal.surface);
                    if linked {
                        icons.paint_ui(
                            ui,
                            icon_rect.shrink(7.0),
                            "arch:folder-4-line",
                            15.0,
                            pal.success_deep,
                        );
                    } else {
                        icons.paint_ui(
                            ui,
                            icon_rect.shrink(7.0),
                            "arch:folder-4-line",
                            15.0,
                            pal.brand,
                        );
                    }
                    let btn_reserved = if linked { 74.0 } else { 0.0 };
                    let content_w = (ui.available_width() - btn_reserved - 4.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        vec2(content_w, 42.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = if linked {
                                if total == 1 {
                                    let l = &links[0];
                                    let state_txt = if l.link.enabled {
                                        "已关联："
                                    } else {
                                        "同步已暂停："
                                    };
                                    format!("{state_txt}{}", l.link.local_root)
                                } else {
                                    format!(
                                        "已关联 {} 个文件夹（{} 个已开启）",
                                        total, enabled_count
                                    )
                                }
                            } else {
                                "还没有关联的文件夹，在下方选择本地文件夹和云端目录即可开启。"
                                    .to_string()
                            };
                            if linked {
                                let max_w = (ui.available_width() - 4.0).max(80.0);
                                let g = ellipsis_galley(ui, &title, 12.0, pal.text, max_w);
                                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                                ui.painter().galley(r.min, g, pal.text);
                            } else {
                                cs_wrapped(ui, pal, &title, 12.0, pal.secondary);
                            }
                            if linked {
                                let l = &links[0];
                                let provider_name = state.provider_label(&l.link.provider_id);
                                let cloud_dir = if l.link.cloud_root.is_empty() {
                                    "根目录".to_string()
                                } else {
                                    l.link.cloud_root.clone()
                                };
                                let latest =
                                    links.iter().map(|x| x.last_sync_ms).max().unwrap_or(0);
                                let last = if latest > 0 {
                                    fmt_time(latest)
                                } else {
                                    "尚未同步".to_string()
                                };
                                let sub = if total == 1 {
                                    format!("{provider_name} / {cloud_dir} · 上次同步 {last}")
                                } else {
                                    format!("共 {total} 个目录 · 最近同步 {last}")
                                };
                                let max_w = (ui.available_width() - 4.0).max(80.0);
                                let g = ellipsis_galley(ui, &sub, 11.0, pal.muted_text, max_w);
                                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                                ui.painter().galley(r.min, g, pal.muted_text);
                            }
                        },
                    );
                    if linked {
                        ui.vertical_centered(|ui| {
                            if cs_button(ui, pal, "立即同步", CsBtnKind::BrandOutline, 26.0)
                                .clicked()
                            {
                                sync_all_clicked = true;
                            }
                        });
                    }
                });
            });
        if sync_all_clicked {
            for item in &links {
                if item.link.enabled && !item.syncing {
                    state.folder_sync_now(&item.link.id);
                }
            }
        }

        // 已有链接管理列表（保留多文件夹管理能力）
        if linked {
            ui.add_space(8.0);
            for (i, item) in links.iter().enumerate() {
                if i > 0 {
                    ui.add_space(6.0);
                }
                folder_link_row(ui, pal, icons, state, item);
            }
        }

        // 折叠/展开
        if !state.folder_section_open {
            return;
        }
        cs_divider(ui, pal, 17.0, 15.0);
        cs_label(ui, "新增同步文件夹", 12.5, pal.text, true);
        ui.add_space(12.0);

        // 云盘
        cs_label(ui, "云盘", 11.5, pal.secondary, true);
        ui.add_space(6.0);
        let mut options: Vec<(String, String)> = vec![(
            OFFICIAL_PROVIDER_ID.to_string(),
            "Markd 官方云盘".to_string(),
        )];
        for (c, _) in &state.providers {
            options.push((c.id.clone(), c.name.clone()));
        }
        if state.folder_draft_provider.is_empty() {
            state.folder_draft_provider = state.active_id().to_string();
        }
        if !options
            .iter()
            .any(|(id, _)| *id == state.folder_draft_provider)
        {
            state.folder_draft_provider = options[0].0.clone();
        }
        let names: Vec<String> = options.iter().map(|(_, n)| n.clone()).collect();
        let cur_idx = options
            .iter()
            .position(|(id, _)| *id == state.folder_draft_provider)
            .unwrap_or(0);
        if let Some(picked) = cs_dropdown(ui, pal, &names[cur_idx], 168.0, 35.0, &names) {
            state.folder_draft_provider = options[picked].0.clone();
        }
        ui.add_space(11.0);

        // 云端目录
        cs_label(ui, "云端目录", 11.5, pal.secondary, true);
        ui.add_space(6.0);
        let full_w = ui.available_width();
        let _ = cs_input(
            ui,
            pal,
            &mut state.folder_draft_cloud,
            "留空 = 云盘根目录，例如：笔记 / 项目",
            full_w,
            35.0,
            false,
        );
        ui.add_space(11.0);

        // 本地文件夹
        cs_label(ui, "本地文件夹", 11.5, pal.secondary, true);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let picker_label = "选择文件夹...";
            let btn_w = cs_text_galley(ui, picker_label, 12.5, pal.text, true)
                .size()
                .x
                + 28.0;
            let input_w = (full_w - btn_w - 8.0).max(120.0);
            let _ = cs_input(
                ui,
                pal,
                &mut state.folder_draft_local,
                "本机文件夹的绝对路径，例如：/Users/me/笔记",
                input_w,
                35.0,
                true,
            );
            if cs_button(ui, pal, picker_label, CsBtnKind::Outline, 35.0).clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    state.folder_draft_local = dir.to_string_lossy().to_string();
                    if state.folder_draft_cloud.trim().is_empty() {
                        if let Some(name) = dir.file_name() {
                            state.folder_draft_cloud = name.to_string_lossy().to_string();
                        }
                    }
                }
            }
        });

        // 校验提示
        let local_trim = state.folder_draft_local.trim().to_string();
        let local_ok = !local_trim.is_empty() && std::path::Path::new(&local_trim).is_dir();
        if !local_trim.is_empty() && !local_ok {
            ui.add_space(5.0);
            cs_label(ui, "这个路径不存在或不是文件夹", 11.5, pal.danger, false);
        }

        // 操作行
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_enabled_ui(local_ok, |ui| {
                if cs_button(ui, pal, "开启同步", CsBtnKind::Primary, 35.0).clicked() {
                    let provider = state.folder_draft_provider.clone();
                    let cloud = state.folder_draft_cloud.trim().to_string();
                    state.folder_add(provider, cloud, local_trim.clone());
                    state.folder_draft_cloud.clear();
                    state.folder_draft_local.clear();
                }
            });
            if cs_button(ui, pal, "清空", CsBtnKind::Text, 35.0).clicked() {
                state.folder_draft_cloud.clear();
                state.folder_draft_local.clear();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = "自动每 10 秒轮询一次，也可随时手动立即同步";
                let max_w = ui.available_width().max(80.0);
                let g = ellipsis_galley(ui, hint, 10.5, pal.muted_text, max_w);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, pal.muted_text);
            });
        });
    });
}

/// 一条已关联的同步文件夹：保持多连接管理能力，外观沿用设计稿的浅色圆角卡片风格。
fn folder_link_row(
    ui: &mut Ui,
    pal: &CsPal,
    icons: &mut IconCache,
    state: &mut CloudUiState,
    item: &markd_core_cloud::worker::FolderLinkStatus,
) {
    let link = &item.link;
    let local_name = std::path::Path::new(&link.local_root)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| link.local_root.clone());
    let cloud_display = if link.cloud_root.is_empty() {
        "云盘根目录".to_string()
    } else {
        link.cloud_root.clone()
    };
    let provider_name = state.provider_label(&link.provider_id);
    let paused = !link.enabled;

    egui::Frame::new()
        .fill(pal.surface_soft)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(0.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                ui.painter()
                    .rect_filled(r, CornerRadius::same(8), pal.surface);
                icons.paint_ui(
                    ui,
                    r.shrink(6.0),
                    "arch:folder-4-line",
                    14.0,
                    if paused { pal.muted_text } else { pal.brand },
                );
                let confirming_now =
                    state.folder_confirm_remove.as_deref() == Some(link.id.as_str());
                let actions_w = if confirming_now { 126.0 } else { 190.0 };
                let text_w = (ui.available_width() - actions_w - 4.0).max(120.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 34.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(text_w);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let g = ellipsis_galley(
                                ui,
                                &ellipsis_str(&local_name, 16),
                                12.5,
                                pal.text,
                                text_w * 0.62,
                            );
                            let (tr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                            ui.painter().galley(tr.min, g, pal.text);
                            let (tag, color) = if paused {
                                ("已暂停", pal.muted_text)
                            } else if item.syncing {
                                ("同步中…", pal.brand_deep)
                            } else if item.last_sync_ms == 0 {
                                ("等待首次同步", pal.brand_deep)
                            } else if item.ok {
                                ("已同步", pal.success_deep)
                            } else {
                                ("同步异常", pal.danger)
                            };
                            cs_tag(ui, pal, tag, color);
                        });
                        let path_line = format!(
                            "本地 {} ⇄ 云端 {} / {}",
                            ellipsis_str(&link.local_root, 20),
                            provider_name,
                            cloud_display
                        );
                        let g = ellipsis_galley(ui, &path_line, 10.5, pal.muted_text, text_w);
                        let (pr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(pr.min, g, pal.muted_text);
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let confirming =
                        state.folder_confirm_remove.as_deref() == Some(link.id.as_str());
                    if confirming {
                        if cs_button(ui, pal, "确认解除", CsBtnKind::DangerSoft, 24.0).clicked()
                        {
                            state.folder_remove(&link.id);
                        }
                        if cs_button(ui, pal, "取消", CsBtnKind::Text, 24.0).clicked() {
                            state.folder_confirm_remove = None;
                        }
                    } else {
                        if cs_button(ui, pal, "解除关联", CsBtnKind::DangerText, 24.0).clicked()
                        {
                            state.folder_confirm_remove = Some(link.id.clone());
                        }
                        let toggle_label = if paused { "恢复" } else { "暂停" };
                        if cs_button(ui, pal, toggle_label, CsBtnKind::Text, 24.0).clicked() {
                            state.folder_set_enabled(&link.id, paused);
                        }
                        ui.add_enabled_ui(!item.syncing, |ui| {
                            if cs_button(ui, pal, "立即同步", CsBtnKind::BrandOutline, 24.0)
                                .clicked()
                            {
                                state.folder_sync_now(&link.id);
                            }
                        });
                    }
                });
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (color, text) = if paused {
                    (
                        pal.muted_text,
                        format!(
                            "已暂停自动同步 · 最近一次：{}",
                            if item.summary.is_empty() {
                                "尚未同步".into()
                            } else {
                                item.summary.clone()
                            }
                        ),
                    )
                } else if item.syncing {
                    (pal.brand_deep, "正在对齐本地与云端…".to_string())
                } else if item.last_sync_ms == 0 {
                    (pal.muted_text, "尚未同步，点击「立即同步」开始".to_string())
                } else {
                    (
                        if item.ok {
                            pal.success_deep
                        } else {
                            pal.danger
                        },
                        format!("{} · {}", fmt_time(item.last_sync_ms), item.summary),
                    )
                };
                let (dot, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 2.6, color);
                let g = ellipsis_galley(ui, &text, 10.5, color, ui.available_width().max(80.0));
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, color);
            });
        });
}

/// 路径过长时中间省略（保留首尾便于辨认）。
fn ellipsis_str(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 8 {
        return s.to_string();
    }
    let head = (max_chars - 1) / 2;
    let tail = max_chars - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[chars.len() - tail..].iter());
    out
}

#[derive(Clone, Copy)]
enum BlankMenuAction {
    Paste,
    NewFile,
    UploadFile,
    UploadFolder,
    Refresh,
}

/// 列表空白处右键菜单：新建文件 / 上传文件 / 上传文件夹 / 刷新。
/// 返回 (选中的动作, 菜单是否保持打开)。
/// 右键「输出转换」：选择保存位置后请求云端内容并转换写出。
fn export_cloud_file(menu: &ItemMenuState, format: ExportFormat, state: &mut CloudUiState) {
    let (stem, _) = split_name_ext(&menu.name);
    let default_name = format!("{stem}.{}", format.ext());
    let filter_name = format!("{} 文件", format.label());
    let picked = rfd::FileDialog::new()
        .add_filter(filter_name, &[format.ext()])
        .set_file_name(&default_name)
        .save_file();
    let Some(mut dst) = picked else { return };
    if dst.extension().is_none() {
        let mut name = dst
            .file_name()
            .map(|s| s.to_os_string())
            .unwrap_or_default();
        name.push(".");
        name.push(format.ext());
        dst.set_file_name(name);
    }
    state.export_file(&menu.file_id, menu.rev, &menu.name, format, dst);
}

/// 链接路径：逐字符做最小百分号转义（空格 / 中文等保留可读字符，只转义分隔与保留字符）。
fn encode_link_path(rel: &str) -> String {
    let mut out = String::new();
    for ch in rel.chars() {
        match ch {
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            '%' => out.push_str("%25"),
            _ => out.push(ch),
        }
    }
    out
}

/// 在桌面创建一个 Markdown 快捷方式（指向云盘逻辑路径），重名自动加序号。
fn create_desktop_shortcut(
    menu: &ItemMenuState,
    provider_id: &str,
) -> std::io::Result<std::path::PathBuf> {
    let desktop = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Desktop"))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "未找到桌面目录"))?;
    std::fs::create_dir_all(&desktop)?;
    let (stem, _) = split_name_ext(&menu.name);
    let base = format!("{stem} - 云盘快捷方式");
    let mut path = desktop.join(format!("{base}.md"));
    let mut n = 2;
    while path.exists() {
        path = desktop.join(format!("{base} {n}.md"));
        n += 1;
    }
    let link = format!(
        "markd://cloud/{}/{}",
        provider_id,
        encode_link_path(&menu.rel)
    );
    let body = format!(
        "# {} 的云盘快捷方式\n\n[在 Markd 云盘中打开]({})\n\n- 云盘位置：`{}`\n- 类型：{}\n",
        menu.name,
        link,
        menu.rel,
        if menu.is_dir { "文件夹" } else { "文件" }
    );
    std::fs::write(&path, body)?;
    Ok(path)
}

fn blank_context_menu(
    ctx: &egui::Context,
    theme: &Theme,
    click_pos: Pos2,
    just_opened: bool,
    has_clipboard: bool,
) -> (Option<BlankMenuAction>, bool) {
    const MENU_W: f32 = 176.0;
    const ITEM_H: f32 = 30.0;
    const PAD: f32 = 6.0;
    let item_count = if has_clipboard { 5.0 } else { 4.0 };
    let est_h: f32 = PAD * 2.0 + ITEM_H * item_count + 11.0;
    let screen = ctx.viewport_rect();
    let pos = pos2(
        click_pos.x.clamp(
            screen.left() + 8.0,
            (screen.right() - MENU_W - 8.0).max(screen.left() + 8.0),
        ),
        click_pos.y.clamp(
            screen.top() + 8.0,
            (screen.bottom() - est_h - 8.0).max(screen.top() + 8.0),
        ),
    );
    let dark = is_dark(theme);
    let fill = if dark {
        Color32::from_rgb(30, 32, 37)
    } else {
        Color32::WHITE
    };
    let border = if dark {
        Color32::from_rgb(58, 63, 76)
    } else {
        Color32::from_rgb(224, 228, 236)
    };
    let mut action: Option<BlankMenuAction> = None;
    let area = egui::Area::new(egui::Id::unique("cloud_blank_context_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(10.0)
                .inner_margin(Margin::same(PAD as i8))
                .shadow(egui::Shadow {
                    offset: [0, 5],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 110 } else { 40 }),
                })
                .show(ui, |ui| {
                    ui.set_width(MENU_W - PAD * 2.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let item = |ui: &mut Ui, label: &str| -> bool {
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), ITEM_H),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(6),
                                if dark {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                                } else {
                                    alpha(theme.accent, 18)
                                },
                            );
                        }
                        ui.painter().text(
                            pos2(rect.left() + 10.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(13.5),
                            theme.text,
                        );
                        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                    };
                    if has_clipboard && item(ui, "粘贴") {
                        action = Some(BlankMenuAction::Paste);
                    }
                    if item(ui, "新建文件") {
                        action = Some(BlankMenuAction::NewFile);
                    }
                    if item(ui, "上传文件") {
                        action = Some(BlankMenuAction::UploadFile);
                    }
                    if item(ui, "上传文件夹") {
                        action = Some(BlankMenuAction::UploadFolder);
                    }
                    // 分隔线
                    let (sep, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 11.0), Sense::hover());
                    ui.painter().line_segment(
                        [
                            pos2(sep.left() + 2.0, sep.center().y),
                            pos2(sep.right() - 2.0, sep.center().y),
                        ],
                        Stroke::new(1.0, hairline(theme)),
                    );
                    if item(ui, "刷新") {
                        action = Some(BlankMenuAction::Refresh);
                    }
                });
        });
    let rect = area.response.rect;
    let mut keep = true;
    if !just_opened {
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| !rect.contains(p));
        if esc || outside {
            keep = false;
        }
    }
    if action.is_some() {
        keep = false;
    }
    (action, keep)
}

#[derive(Clone, Copy)]
enum ItemMenuAction {
    Copy,
    Rename,
    Share,
    Open,
    Preview,
    ExportHtml,
    ExportTxt,
    Download,
    CopyLink,
    OtherDevice,
    History,
    Move,
    CopyTo,
    AddToSync,
    Tags,
    Favorite,
    ShortcutPin,
    ShortcutDesktop,
    Delete,
}

#[derive(Clone, Copy)]
enum CtxIcon {
    Copy,
    Rename,
    Share,
    Open,
    Preview,
    Convert,
    Download,
    Link,
    Devices,
    History,
    Move,
    CopyTo,
    Add,
    Tag,
    Shortcut,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubKind {
    Export,
    AddTo,
    Shortcut,
}

/// 子菜单展开状态（跨帧记住，避免指针移入子菜单时主菜单行失去 hover 导致闪退）。
#[derive(Clone, Copy)]
struct SubState {
    kind: SubKind,
    anchor_top: f32,
}

/// 自绘右键菜单小图标（线性风格，避免引入额外图标资源）。
fn paint_ctx_icon(ui: &Ui, rect: Rect, kind: CtxIcon, color: Color32) {
    let p = ui.painter();
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let st = Stroke::new(1.4, color);
    match kind {
        CtxIcon::Copy | CtxIcon::CopyTo => {
            let back =
                Rect::from_center_size(c + vec2(-s * 0.22, -s * 0.22), vec2(s * 1.25, s * 1.25));
            let front =
                Rect::from_center_size(c + vec2(s * 0.22, s * 0.22), vec2(s * 1.25, s * 1.25));
            p.rect_stroke(back, CornerRadius::same(2), st, StrokeKind::Middle);
            p.rect_stroke(front, CornerRadius::same(2), st, StrokeKind::Middle);
        }
        CtxIcon::Rename => {
            p.line_segment(
                [c + vec2(-s * 0.62, s * 0.62), c + vec2(s * 0.55, -s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.25, -s * 0.62), c + vec2(s * 0.62, -s * 0.25)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.62, s * 0.62), c + vec2(-s * 0.28, s * 0.52)],
                st,
            );
        }
        CtxIcon::Share | CtxIcon::Shortcut => {
            // 方框 + 右上箭头
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.15),
                    c + vec2(-s * 0.55, s * 0.55),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.55), c + vec2(s * 0.15, s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.15, s * 0.55), c + vec2(s * 0.15, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.1, -s * 0.55), c + vec2(s * 0.55, -s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(s * 0.55, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(-s * 0.05, s * 0.05)],
                st,
            );
        }
        CtxIcon::Open => {
            // 方框 + 斜箭头（打开）
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.15),
                    c + vec2(-s * 0.55, s * 0.55),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.55), c + vec2(s * 0.15, s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.15, s * 0.55), c + vec2(s * 0.15, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.1, -s * 0.55), c + vec2(s * 0.55, -s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(s * 0.55, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(-s * 0.05, s * 0.05)],
                st,
            );
        }
        CtxIcon::Preview => {
            // 文档 + 放大镜
            let doc = Rect::from_center_size(c + vec2(-s * 0.12, 0.0), vec2(s * 1.15, s * 1.35));
            p.rect_stroke(doc, CornerRadius::same(2), st, StrokeKind::Middle);
            p.line_segment(
                [c + vec2(-s * 0.25, -s * 0.25), c + vec2(s * 0.1, -s * 0.25)],
                st,
            );
            p.line_segment([c + vec2(-s * 0.25, 0.0), c + vec2(s * 0.05, 0.0)], st);
            p.circle_stroke(c + vec2(s * 0.35, s * 0.35), s * 0.32, st);
            p.line_segment(
                [c + vec2(s * 0.55, s * 0.55), c + vec2(s * 0.78, s * 0.78)],
                st,
            );
        }
        CtxIcon::Convert => {
            // 双向箭头（转换）
            p.line_segment(
                [
                    c + vec2(-s * 0.62, -s * 0.28),
                    c + vec2(s * 0.62, -s * 0.28),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.32, -s * 0.55), c + vec2(s * 0.62, -s * 0.28)],
                st,
            );
            p.line_segment([c + vec2(s * 0.32, 0.0), c + vec2(s * 0.62, -s * 0.28)], st);
            p.line_segment(
                [c + vec2(-s * 0.62, s * 0.28), c + vec2(s * 0.62, s * 0.28)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.32, 0.0), c + vec2(-s * 0.62, s * 0.28)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.32, s * 0.55), c + vec2(-s * 0.62, s * 0.28)],
                st,
            );
        }
        CtxIcon::Download => {
            p.line_segment([c + vec2(0.0, -s * 0.62), c + vec2(0.0, s * 0.22)], st);
            p.line_segment(
                [c + vec2(-s * 0.36, -s * 0.14), c + vec2(0.0, s * 0.22)],
                st,
            );
            p.line_segment([c + vec2(s * 0.36, -s * 0.14), c + vec2(0.0, s * 0.22)], st);
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.36), c + vec2(-s * 0.55, s * 0.6)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.6), c + vec2(s * 0.55, s * 0.6)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, s * 0.6), c + vec2(s * 0.55, s * 0.36)],
                st,
            );
        }
        CtxIcon::Link => {
            // 两节相扣的链环
            p.circle_stroke(c + vec2(-s * 0.28, s * 0.28), s * 0.35, st);
            p.circle_stroke(c + vec2(s * 0.28, -s * 0.28), s * 0.35, st);
            p.line_segment(
                [c + vec2(-s * 0.1, s * 0.1), c + vec2(s * 0.1, -s * 0.1)],
                st,
            );
        }
        CtxIcon::Devices => {
            // 显示器 + 手机
            let mon =
                Rect::from_center_size(c + vec2(-s * 0.16, -s * 0.1), vec2(s * 1.15, s * 0.85));
            p.rect_stroke(mon, CornerRadius::same(1), st, StrokeKind::Middle);
            p.line_segment(
                [c + vec2(-s * 0.16, s * 0.32), c + vec2(-s * 0.16, s * 0.62)],
                st,
            );
            let phone =
                Rect::from_center_size(c + vec2(s * 0.62, s * 0.38), vec2(s * 0.42, s * 0.72));
            p.rect_stroke(phone, CornerRadius::same(1), st, StrokeKind::Middle);
        }
        CtxIcon::History => {
            // 时钟
            p.circle_stroke(c, s * 0.62, st);
            p.line_segment([c, c + vec2(0.0, -s * 0.34)], st);
            p.line_segment([c, c + vec2(s * 0.28, 0.0)], st);
        }
        CtxIcon::Move => {
            p.line_segment([c + vec2(-s * 0.6, 0.0), c + vec2(s * 0.45, 0.0)], st);
            p.line_segment([c + vec2(s * 0.15, -s * 0.32), c + vec2(s * 0.48, 0.0)], st);
            p.line_segment([c + vec2(s * 0.15, s * 0.32), c + vec2(s * 0.48, 0.0)], st);
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.55),
                    c + vec2(-s * 0.55, s * 0.55),
                ],
                st,
            );
        }
        CtxIcon::Add => {
            p.line_segment([c + vec2(-s * 0.55, 0.0), c + vec2(s * 0.55, 0.0)], st);
            p.line_segment([c + vec2(0.0, -s * 0.55), c + vec2(0.0, s * 0.55)], st);
        }
        CtxIcon::Tag => {
            let pts = vec![
                c + vec2(-s * 0.62, -s * 0.18),
                c + vec2(-s * 0.15, -s * 0.62),
                c + vec2(s * 0.62, -s * 0.62),
                c + vec2(s * 0.62, s * 0.15),
                c + vec2(s * 0.15, s * 0.62),
                c + vec2(-s * 0.62, s * 0.15),
            ];
            for i in 0..pts.len() {
                p.line_segment([pts[i], pts[(i + 1) % pts.len()]], st);
            }
            p.circle_filled(c + vec2(s * 0.28, -s * 0.28), 1.5, color);
        }
        CtxIcon::Delete => {
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.42),
                    c + vec2(s * 0.55, -s * 0.42),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.2, -s * 0.55), c + vec2(s * 0.2, -s * 0.55)],
                st,
            );
            p.line_segment(
                [
                    c + vec2(-s * 0.42, -s * 0.42),
                    c + vec2(-s * 0.34, s * 0.58),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.42, -s * 0.42), c + vec2(s * 0.34, s * 0.58)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.34, s * 0.58), c + vec2(s * 0.34, s * 0.58)],
                st,
            );
        }
    }
}

/// 条目右键菜单：顶部快捷操作（复制 / 重命名 / 分享），下方按类型（文件夹 / 文件）展示完整操作。
fn item_context_menu(
    ctx: &egui::Context,
    theme: &Theme,
    menu: &ItemMenuState,
    just_opened: bool,
    is_favorite: bool,
) -> (Option<ItemMenuAction>, bool) {
    const MENU_W: f32 = 204.0;
    const PAD: f32 = 6.0;
    const ITEM_H: f32 = 30.0;
    const SEP_H: f32 = 9.0;
    let (rows, seps) = if menu.is_dir { (8.0, 4.0) } else { (14.0, 6.0) };
    let est_h = PAD * 2.0 + 54.0 + seps * SEP_H + rows * ITEM_H;
    let screen = ctx.viewport_rect();
    let pos = pos2(
        menu.pos.x.clamp(
            screen.left() + 8.0,
            (screen.right() - MENU_W - 8.0).max(screen.left() + 8.0),
        ),
        menu.pos.y.clamp(
            screen.top() + 8.0,
            (screen.bottom() - est_h - 8.0).max(screen.top() + 8.0),
        ),
    );
    let dark = is_dark(theme);
    let fill = if dark {
        Color32::from_rgb(30, 32, 37)
    } else {
        Color32::WHITE
    };
    let border = if dark {
        Color32::from_rgb(58, 63, 76)
    } else {
        Color32::from_rgb(224, 228, 236)
    };
    let hover_fill = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    } else {
        alpha(theme.accent, 18)
    };
    let sub_id = egui::Id::unique("cloud_item_submenu");
    if just_opened {
        ctx.data_mut(|d| d.remove::<SubState>(sub_id));
    }
    let inner_w = MENU_W - PAD * 2.0;
    let mut action: Option<ItemMenuAction> = None;
    let mut hover_sub: Option<SubState> = None;
    let area = egui::Area::new(egui::Id::unique("cloud_item_context_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(10.0)
                .inner_margin(Margin::same(PAD as i8))
                .shadow(egui::Shadow {
                    offset: [0, 5],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 110 } else { 40 }),
                })
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    // 顶部三个图标按钮：复制 / 重命名 / 分享
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let bw = (inner_w - 8.0) / 3.0;
                        let mut quick =
                            |ui: &mut Ui, kind: CtxIcon, label: &str, act: ItemMenuAction| {
                                let (r, resp) =
                                    ui.allocate_exact_size(vec2(bw, 54.0), Sense::click());
                                if resp.hovered() {
                                    ui.painter()
                                        .rect_filled(r, CornerRadius::same(7), hover_fill);
                                }
                                let ir = Rect::from_center_size(
                                    pos2(r.center().x, r.top() + 19.0),
                                    vec2(20.0, 20.0),
                                );
                                paint_ctx_icon(ui, ir, kind, theme.text);
                                ui.painter().text(
                                    pos2(r.center().x, r.top() + 40.0),
                                    Align2::CENTER_CENTER,
                                    label,
                                    FontId::proportional(11.5),
                                    theme.text,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    action = Some(act);
                                }
                            };
                        quick(ui, CtxIcon::Copy, "复制", ItemMenuAction::Copy);
                        quick(ui, CtxIcon::Rename, "重命名", ItemMenuAction::Rename);
                        quick(ui, CtxIcon::Share, "分享", ItemMenuAction::Share);
                    });
                    let sep = |ui: &mut Ui| {
                        let (r, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), SEP_H), Sense::hover());
                        ui.painter().line_segment(
                            [
                                pos2(r.left() + 2.0, r.center().y),
                                pos2(r.right() - 2.0, r.center().y),
                            ],
                            Stroke::new(1.0, hairline(theme)),
                        );
                    };
                    let draw_row = |ui: &mut Ui,
                                    icon: CtxIcon,
                                    label: &str,
                                    arrow: bool,
                                    danger: bool|
                     -> Response {
                        let (r, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), ITEM_H),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(r, CornerRadius::same(6), hover_fill);
                        }
                        let ir = Rect::from_center_size(
                            pos2(r.left() + 16.0, r.center().y),
                            vec2(17.0, 17.0),
                        );
                        let col = if danger && resp.hovered() {
                            RED
                        } else {
                            theme.text
                        };
                        paint_ctx_icon(ui, ir, icon, col);
                        ui.painter().text(
                            pos2(r.left() + 32.0, r.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(13.5),
                            col,
                        );
                        if arrow {
                            let c = pos2(r.right() - 13.0, r.center().y);
                            let st = Stroke::new(1.3, theme.dim);
                            ui.painter()
                                .line_segment([c + vec2(-2.5, -4.0), c + vec2(1.5, 0.0)], st);
                            ui.painter()
                                .line_segment([c + vec2(1.5, 0.0), c + vec2(-2.5, 4.0)], st);
                        }
                        resp.on_hover_cursor(CursorIcon::PointingHand)
                    };

                    sep(ui);
                    if menu.is_dir {
                        let r = draw_row(ui, CtxIcon::Open, "打开", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Open);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Download, "批量下载", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Download);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Move, "移动到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Move);
                        }
                        let r = draw_row(ui, CtxIcon::CopyTo, "复制到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::CopyTo);
                        }
                        let r = draw_row(ui, CtxIcon::Add, "添加到", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::AddTo,
                                anchor_top: r.rect.top(),
                            });
                        }
                        let r = draw_row(ui, CtxIcon::Tag, "标签", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Tags);
                        }
                        let fav_label = if is_favorite { "取消收藏" } else { "收藏" };
                        let r = draw_row(ui, CtxIcon::Shortcut, fav_label, false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Favorite);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Delete, "删除文件夹", false, true);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Delete);
                        }
                    } else {
                        let r = draw_row(ui, CtxIcon::Open, "打开", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Open);
                        }
                        let r = draw_row(ui, CtxIcon::Preview, "预览", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Preview);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Convert, "导出转换", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::Export,
                                anchor_top: r.rect.top(),
                            });
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Download, "下载", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Download);
                        }
                        let r = draw_row(ui, CtxIcon::Link, "复制链接", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::CopyLink);
                        }
                        let r = draw_row(ui, CtxIcon::Devices, "其他设备查看", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::OtherDevice);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::History, "历史版本", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::History);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Move, "移动到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Move);
                        }
                        let r = draw_row(ui, CtxIcon::CopyTo, "复制到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::CopyTo);
                        }
                        let r = draw_row(ui, CtxIcon::Add, "添加到", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::AddTo,
                                anchor_top: r.rect.top(),
                            });
                        }
                        let r = draw_row(ui, CtxIcon::Tag, "标签", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Tags);
                        }
                        let fav_label = if is_favorite { "取消收藏" } else { "收藏" };
                        let r = draw_row(ui, CtxIcon::Shortcut, fav_label, false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Favorite);
                        }
                        let r = draw_row(ui, CtxIcon::Shortcut, "添加快捷方式到", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::Shortcut,
                                anchor_top: r.rect.top(),
                            });
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Delete, "删除文件", false, true);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Delete);
                        }
                    }
                });
        });
    let main_rect = area.response.rect;

    // 子菜单（导出转换 / 添加到 / 添加快捷方式到）
    let prev_sub: Option<SubState> = ctx.data(|d| d.get_temp::<SubState>(sub_id));
    let active_sub = hover_sub.or(prev_sub);
    let mut sub_rect: Option<Rect> = None;
    if let Some(st) = active_sub {
        ctx.data_mut(|d| d.insert_temp(sub_id, st));
        const SUB_W: f32 = 168.0;
        const SUB_PAD: f32 = 6.0;
        const SUB_ITEM_H: f32 = 30.0;
        let sub_h = match st.kind {
            SubKind::Export => SUB_PAD * 2.0 + SUB_ITEM_H * 2.0,
            SubKind::AddTo => SUB_PAD * 2.0 + SUB_ITEM_H,
            SubKind::Shortcut => SUB_PAD * 2.0 + SUB_ITEM_H * 2.0,
        };
        let sx =
            (main_rect.right() - 3.0).min((screen.right() - SUB_W - 8.0).max(screen.left() + 8.0));
        let sy = st.anchor_top.clamp(
            screen.top() + 8.0,
            (screen.bottom() - sub_h - 8.0).max(screen.top() + 8.0),
        );
        let sub_area = egui::Area::new(egui::Id::unique("cloud_item_submenu_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(sx, sy))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(10.0)
                    .inner_margin(Margin::same(SUB_PAD as i8))
                    .shadow(egui::Shadow {
                        offset: [0, 5],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(
                            0,
                            0,
                            0,
                            if dark { 110 } else { 40 },
                        ),
                    })
                    .show(ui, |ui| {
                        ui.set_width(SUB_W - SUB_PAD * 2.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        let draw_sub_row = |ui: &mut Ui, label: &str| -> bool {
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), SUB_ITEM_H),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(r, CornerRadius::same(6), hover_fill);
                            }
                            ui.painter().text(
                                pos2(r.left() + 14.0, r.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(13.0),
                                theme.text,
                            );
                            resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                        };
                        match st.kind {
                            SubKind::Export => {
                                if draw_sub_row(ui, "导出为 HTML…") {
                                    action = Some(ItemMenuAction::ExportHtml);
                                }
                                if draw_sub_row(ui, "导出为纯文本…") {
                                    action = Some(ItemMenuAction::ExportTxt);
                                }
                            }
                            SubKind::AddTo => {
                                if draw_sub_row(ui, "同步文件夹…") {
                                    action = Some(ItemMenuAction::AddToSync);
                                }
                            }
                            SubKind::Shortcut => {
                                if draw_sub_row(ui, "云盘快捷访问") {
                                    action = Some(ItemMenuAction::ShortcutPin);
                                }
                                if draw_sub_row(ui, "桌面") {
                                    action = Some(ItemMenuAction::ShortcutDesktop);
                                }
                            }
                        }
                    });
            });
        sub_rect = Some(sub_area.response.rect);
    }

    let mut keep = true;
    if !just_opened {
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                !main_rect.contains(p) && !sub_rect.is_some_and(|r| r.contains(p))
            });
        if esc || outside {
            keep = false;
        }
    }
    if action.is_some() {
        keep = false;
    }
    if !keep {
        ctx.data_mut(|d| d.remove::<SubState>(sub_id));
    }
    (action, keep)
}

/// 云盘页弹窗：移动到 / 复制到 目标选择、删除确认、标签编辑。
/// 编辑器标签页首次手动上传本地文档时，全应用范围显示的「上传到」确认面板。
/// 默认填充设置里的默认同步目录，用户可改到任意云盘文件夹或现场新建。
pub fn tab_upload_dialog(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    let Some(dlg) = state.tab_upload_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut cancel = false;
    let mut confirm = false;
    let mut target = dlg.target_parent.clone();
    let mut new_folder = dlg.new_folder.clone();
    let mut new_fresh = dlg.new_folder_fresh;
    let mut create_folder: Option<String> = None;
    let choices = state.folder_choices.clone();
    let loading = state.folder_choices_loading;
    egui::Window::new("上传到云盘")
        .id(egui::Id::unique("cloud_tab_upload_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(440.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                RichText::new(format!("要上传：「{}」", dlg.name))
                    .size(13.0)
                    .color(theme.text),
            );
            ui.add_space(4.0);
            let target_label = if target.is_empty() {
                "根目录".to_string()
            } else {
                format!("根目录 / {}", target.replace('/', " / "))
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("目标位置：").size(12.0).color(theme.dim));
                ui.label(
                    RichText::new(target_label)
                        .size(12.0)
                        .strong()
                        .color(theme.accent),
                );
            });
            ui.add_space(8.0);
            if loading {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0).color(theme.accent));
                    ui.label(
                        RichText::new("正在读取云盘目录…")
                            .size(12.0)
                            .color(theme.dim),
                    );
                });
            }
            egui::ScrollArea::vertical()
                .id_salt("cloud_tab_upload_folders")
                .max_height(200.0)
                .show(ui, |ui| {
                    if ui.selectable_label(target.is_empty(), "根目录").clicked() {
                        target.clear();
                    }
                    for f in &choices {
                        let depth = f.matches('/').count();
                        let name = f.rsplit('/').next().unwrap_or(f.as_str());
                        let pad = "    ".repeat(depth);
                        let label = format!("{pad}{name}");
                        if ui.selectable_label(target == *f, label).clicked() {
                            target = f.clone();
                        }
                    }
                });
            ui.add_space(6.0);
            if btn(
                ui,
                theme,
                icons,
                Some("ui:add"),
                "在此新建文件夹",
                BtnStyle::Secondary,
                26.0,
            )
            .clicked()
            {
                new_folder = Some(String::new());
                new_fresh = true;
            }
            if let Some(mut nf) = new_folder.clone() {
                let mut cancel_nf = false;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut nf)
                            .hint_text("新文件夹名称")
                            .desired_width(220.0),
                    );
                    if new_fresh {
                        resp.request_focus();
                        new_fresh = false;
                    }
                    let submitted =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (btn(ui, theme, icons, None, "创建", BtnStyle::Primary, 26.0).clicked()
                        || submitted)
                        && !nf.trim().is_empty()
                    {
                        create_folder = Some(nf.trim().to_string());
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 26.0).clicked() {
                        cancel_nf = true;
                    }
                });
                if cancel_nf {
                    new_folder = None;
                    new_fresh = false;
                } else if create_folder.is_none() {
                    new_folder = Some(nf);
                }
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("上传后，这篇文档之后的自动同步会继续更新这里选中的云端文件。")
                    .size(11.5)
                    .color(theme.dim),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(
                    ui,
                    theme,
                    icons,
                    None,
                    "上传到此处",
                    BtnStyle::Primary,
                    30.0,
                )
                .clicked()
                {
                    confirm = true;
                }
                if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                    cancel = true;
                }
            });
        });
    if !open || cancel {
        state.tab_upload_dialog = None;
    } else if let Some(d) = state.tab_upload_dialog.as_mut() {
        d.target_parent = target.clone();
        d.new_folder = new_folder.clone();
        d.new_folder_fresh = new_fresh;
        if let Some(name) = create_folder {
            let _ = state.create_folder_in_tab_upload_dialog(&name);
        } else if confirm {
            state.confirm_tab_upload_dialog();
        }
    }
}

fn cloud_dialogs(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    // 上传到文件夹（手动上传确认）
    if let Some(dlg) = state.upload_dialog.clone() {
        let mut open = true;
        let mut cancel = false;
        let mut confirm = false;
        let mut target = dlg.target_parent.clone();
        let mut keep_root = dlg.keep_root_folder;
        let mut conflict = dlg.conflict;
        let mut new_folder = dlg.new_folder.clone();
        let mut new_fresh = dlg.new_folder_fresh;
        let mut create_folder: Option<String> = None;
        let choices = state.folder_choices.clone();
        let loading = state.folder_choices_loading;
        let has_dir = dlg.sources.iter().any(|p| p.is_dir());
        let file_count = dlg.sources.iter().filter(|p| p.is_file()).count();
        let dir_count = dlg.sources.iter().filter(|p| p.is_dir()).count();
        let summary = if has_dir {
            if dir_count == 1 && file_count == 0 {
                let name = dlg
                    .sources
                    .first()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "文件夹".into());
                format!("文件夹「{name}」")
            } else {
                format!("{file_count} 个文件、{dir_count} 个文件夹")
            }
        } else {
            format!("{file_count} 个文件")
        };
        egui::Window::new("上传到文件夹")
            .id(egui::Id::unique("cloud_upload_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(
                    RichText::new(format!("要上传：{summary}"))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(4.0);
                let target_label = if target.is_empty() {
                    "根目录".to_string()
                } else {
                    format!("根目录 / {}", target.replace('/', " / "))
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("目标位置：").size(12.0).color(theme.dim));
                    ui.label(
                        RichText::new(target_label)
                            .size(12.0)
                            .strong()
                            .color(theme.accent),
                    );
                });
                ui.add_space(8.0);
                if loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(theme.accent));
                        ui.label(
                            RichText::new("正在读取云盘目录…")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    });
                }
                egui::ScrollArea::vertical()
                    .id_salt("cloud_upload_folders")
                    .max_height(210.0)
                    .show(ui, |ui| {
                        if ui.selectable_label(target.is_empty(), "根目录").clicked() {
                            target.clear();
                        }
                        for f in &choices {
                            let depth = f.matches('/').count();
                            let name = f.rsplit('/').next().unwrap_or(f.as_str());
                            let pad = "    ".repeat(depth);
                            let label = format!("{pad}{name}");
                            if ui.selectable_label(target == *f, label).clicked() {
                                target = f.clone();
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if btn(
                        ui,
                        theme,
                        icons,
                        Some("ui:add"),
                        "在此新建文件夹",
                        BtnStyle::Secondary,
                        26.0,
                    )
                    .clicked()
                    {
                        new_folder = Some(String::new());
                        new_fresh = true;
                    }
                });
                if let Some(mut nf) = new_folder.clone() {
                    let mut cancel_nf = false;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut nf)
                                .hint_text("新文件夹名称")
                                .desired_width(220.0),
                        );
                        if new_fresh {
                            resp.request_focus();
                            new_fresh = false;
                        }
                        let submitted =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (btn(ui, theme, icons, None, "创建", BtnStyle::Primary, 26.0).clicked()
                            || submitted)
                            && !nf.trim().is_empty()
                        {
                            create_folder = Some(nf.trim().to_string());
                        }
                        if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 26.0).clicked()
                        {
                            cancel_nf = true;
                        }
                    });
                    if cancel_nf {
                        new_folder = None;
                        new_fresh = false;
                    } else if create_folder.is_none() {
                        new_folder = Some(nf);
                    }
                }
                ui.add_space(8.0);
                if has_dir {
                    ui.checkbox(
                        &mut keep_root,
                        "保留本地文件夹名称（例如上传「项目A」会放到 目标/项目A/…）",
                    );
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("同名文件：").size(12.0).color(theme.dim));
                    egui::ComboBox::from_id_salt("cloud_upload_conflict")
                        .width(150.0)
                        .selected_text(match conflict {
                            UploadConflictPolicy::KeepBoth => "保留两者（自动编号）",
                            UploadConflictPolicy::Overwrite => "覆盖已有文件",
                            UploadConflictPolicy::Skip => "跳过这些文件",
                        })
                        .show_ui(ui, |ui| {
                            for (p, label) in [
                                (UploadConflictPolicy::KeepBoth, "保留两者（自动编号）"),
                                (UploadConflictPolicy::Overwrite, "覆盖已有文件"),
                                (UploadConflictPolicy::Skip, "跳过这些文件"),
                            ] {
                                if ui.selectable_label(conflict == p, label).clicked() {
                                    conflict = p;
                                }
                            }
                        });
                });
                if state.is_official_active() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("官方云盘仅支持 Markdown 文件，其他格式会自动跳过。")
                            .size(11.5)
                            .color(theme.dim),
                    );
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(
                        ui,
                        theme,
                        icons,
                        None,
                        "上传到此处",
                        BtnStyle::Primary,
                        30.0,
                    )
                    .clicked()
                    {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.upload_dialog = None;
        } else {
            // 先写回本帧在弹窗里的修改，再执行创建文件夹 / 确认上传等动作。
            if let Some(d) = state.upload_dialog.as_mut() {
                d.target_parent = target.clone();
                d.keep_root_folder = keep_root;
                d.conflict = conflict;
                d.new_folder = new_folder.clone();
                d.new_folder_fresh = new_fresh;
            }
            if let Some(name) = create_folder {
                let _ = state.create_folder_in_upload_dialog(&name);
            } else if confirm {
                state.confirm_upload_dialog();
            }
        }
    }

    // 移动到 / 复制到
    if let Some(dlg) = state.transfer_dialog.clone() {
        let mut open = true;
        let mut target = dlg.target.clone();
        let mut confirm = false;
        let mut cancel = false;
        let choices = state.folder_choices.clone();
        let loading = state.folder_choices_loading;
        let item_prefixes: Vec<String> = dlg
            .items
            .iter()
            .filter(|it| it.is_dir)
            .map(|it| format!("{}/", it.rel))
            .collect();
        let title = match dlg.mode {
            TransferMode::Move => "移动到",
            TransferMode::Copy => "复制到",
        };
        let item_count = dlg.items.len().max(1);
        egui::Window::new(title)
            .id(egui::Id::unique("cloud_transfer_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(420.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(if item_count > 1 {
                        format!("将选中的 {item_count} 项{}目标文件夹", title)
                    } else {
                        format!("选择「{}」的目标文件夹", dlg.name)
                    })
                    .size(13.0)
                    .color(theme.text),
                );
                ui.add_space(8.0);
                if loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(theme.accent));
                        ui.label(
                            RichText::new("正在读取云盘目录…")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_transfer_folders")
                        .max_height(220.0)
                        .show(ui, |ui| {
                            let root_selected = target.is_empty();
                            if ui
                                .selectable_label(root_selected, "根目录（云盘根）")
                                .clicked()
                            {
                                target.clear();
                            }
                            for f in &choices {
                                let blocked = dlg.items.iter().any(|it| {
                                    it.is_dir
                                        && !it.rel.is_empty()
                                        && (*f == it.rel
                                            || item_prefixes
                                                .iter()
                                                .any(|p| f.starts_with(p)))
                                });
                                if blocked {
                                    continue;
                                }
                                let selected = target == *f;
                                if ui.selectable_label(selected, f).clicked() {
                                    target = f.clone();
                                }
                            }
                        });
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ok_label = if dlg.mode == TransferMode::Move {
                        "移动到这里"
                    } else {
                        "复制到这里"
                    };
                    if btn(ui, theme, icons, None, ok_label, BtnStyle::Primary, 30.0).clicked() {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.transfer_dialog = None;
        } else if confirm {
            state.confirm_transfer(target);
        } else if let Some(d) = state.transfer_dialog.as_mut() {
            d.target = target;
        }
    }

    // 删除确认
    if let Some(dlg) = state.delete_dialog.clone() {
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(if dlg.is_dir {
            "删除文件夹"
        } else {
            "删除文件"
        })
        .id(egui::Id::unique("cloud_delete_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(360.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(
                RichText::new(format!("确定删除「{}」吗？", dlg.name))
                    .size(13.0)
                    .strong()
                    .color(theme.text),
            );
            ui.add_space(4.0);
            let desc = if dlg.is_dir {
                "文件夹及其中所有内容会移入回收站（默认保留 30 天，可随时恢复）。"
            } else {
                "文件会移入回收站（默认保留 30 天，可随时恢复）。"
            };
            ui.label(RichText::new(desc).size(12.0).color(theme.dim));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(
                    ui,
                    theme,
                    icons,
                    None,
                    "确认删除",
                    BtnStyle::DangerSoft,
                    30.0,
                )
                .clicked()
                {
                    confirm = true;
                }
                if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                    cancel = true;
                }
            });
        });
        if !open || cancel {
            state.delete_dialog = None;
        } else if confirm {
            state.delete_dialog = None;
            state.delete_entry(&dlg.file_id);
        }
    }

    // 标签编辑
    if let Some(dlg) = state.tag_dialog.clone() {
        let mut open = true;
        let mut draft = dlg.draft.clone();
        let mut save = false;
        let mut cancel = false;
        egui::Window::new("标签")
            .id(egui::Id::unique("cloud_tag_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(380.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(
                    RichText::new(format!("为「{}」设置标签", dlg.name))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut draft)
                        .hint_text("多个标签用空格或逗号分隔，例如：工作 重要")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("标签仅保存在本机（~/.markd/cloud/tags.json），不会写入云端。")
                        .size(11.0)
                        .color(theme.dim),
                );
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, theme, icons, None, "保存", BtnStyle::Primary, 30.0).clicked() {
                        save = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.tag_dialog = None;
        } else if save {
            state.tag_dialog = None;
            state.save_tags(&dlg.file_id, &draft);
        } else if let Some(d) = state.tag_dialog.as_mut() {
            d.draft = draft;
        }
    }

    // 历史版本列表
    if let Some(dlg) = state.history_dialog.clone() {
        let mut open = true;
        let mut preview_req: Option<i64> = None;
        let mut compare_pair: Option<(i64, i64)> = None;
        egui::Window::new(format!("历史版本 · {}", dlg.name))
            .id(egui::Id::unique("cloud_history_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(440.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                if dlg.loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(theme.accent));
                        ui.label(RichText::new("正在读取历史版本…").size(12.0).color(theme.dim));
                    });
                } else if let Some(err) = &dlg.error {
                    ui.label(RichText::new(err).size(12.5).color(RED));
                    ui.add_space(4.0);
                    ui.label(RichText::new("自定义云盘（本地目录 / WebDAV / S3 / SFTP）会把历史版本保存在 .markd/versions/ 下。").size(11.0).color(theme.dim));
                } else if dlg.versions.is_empty() {
                    ui.label(RichText::new("这个文件还没有历史版本").size(12.5).color(theme.dim));
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_history_list")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for v in &dlg.versions {
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 38.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(6),
                                        alpha(theme.accent, if is_dark(theme) { 26 } else { 16 }),
                                    );
                                }
                                let time = chrono::DateTime::from_timestamp_millis(v.updated_at_ms)
                                    .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                                    .unwrap_or_else(|| "—".to_string());
                                ui.painter().text(
                                    pos2(rect.left() + 10.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    format!("r{}", v.rev),
                                    FontId::proportional(13.0),
                                    theme.text,
                                );
                                ui.painter().text(
                                    pos2(rect.left() + 72.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    time,
                                    FontId::proportional(12.0),
                                    theme.dim,
                                );
                                ui.painter().text(
                                    pos2(rect.left() + 220.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    human_size(v.size),
                                    FontId::proportional(12.0),
                                    theme.dim,
                                );
                                ui.painter().text(
                                    pos2(rect.right() - 12.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    "查看",
                                    FontId::proportional(12.5),
                                    theme.accent,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    preview_req = Some(v.rev);
                                }
                            }
                        });
                    if dlg.versions.len() >= 2 {
                        let mut revs: Vec<i64> = dlg.versions.iter().map(|v| v.rev).collect();
                        revs.sort_unstable();
                        let prev = revs[revs.len() - 2];
                        let latest = revs[revs.len() - 1];
                        ui.add_space(6.0);
                        if ui.button(format!("对比最近两个版本（r{prev} → r{latest}）")).clicked() {
                            compare_pair = Some((prev, latest));
                        }
                    }
                }
            });
        if let Some(rev) = preview_req {
            state.preview_title = Some(format!("{} · 历史版本 r{rev}", dlg.name));
            state.read_version(&dlg.file_id, rev);
        }
        if let Some((from, to)) = compare_pair {
            state.compare_versions(&dlg.file_id, from, to);
            state.history_dialog = None;
        }
        if !open {
            state.history_dialog = None;
        }
    }
}

/// 第二轮增强弹窗：批量删除确认、传输队列、冲突中心、历史版本 diff。
fn cloud_enhancement_dialogs(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    // 批量删除确认
    if let Some(dlg) = state.batch_delete_dialog.clone() {
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("批量删除")
            .id(egui::Id::unique("cloud_batch_delete_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(400.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(
                    RichText::new(format!(
                        "将选中的 {} 项移入回收站？",
                        dlg.items.len()
                    ))
                    .size(13.0)
                    .color(theme.text),
                );
                ui.add_space(6.0);
                let preview: Vec<String> = dlg
                    .items
                    .iter()
                    .take(5)
                    .map(|i| format!("· {}（{}）", i.name, i.rel))
                    .collect();
                for line in preview {
                    ui.label(RichText::new(line).size(12.0).color(theme.dim));
                }
                if dlg.items.len() > 5 {
                    ui.label(
                        RichText::new(format!("… 以及另外 {} 项", dlg.items.len() - 5))
                            .size(12.0)
                            .color(theme.dim),
                    );
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new("删除后可在「回收站」中恢复（默认保留 30 天）。")
                        .size(11.5)
                        .color(theme.dim),
                );
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, theme, icons, None, "移入回收站", BtnStyle::DangerSoft, 30.0)
                        .clicked()
                    {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if confirm {
            state.confirm_batch_delete();
        } else if !open || cancel {
            state.batch_delete_dialog = None;
        }
    }

    // 传输 / 后台任务中心
    if state.transfer_panel_open {
        let mut open = true;
        let tasks = state.transfers.clone();
        let active = tasks
            .iter()
            .filter(|t| {
                matches!(
                    t.state,
                    TransferTaskState::Running | TransferTaskState::Queued
                )
            })
            .count();
        egui::Window::new("传输队列")
            .id(egui::Id::unique("cloud_transfer_center"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "进行中 {active} 项 · 共 {} 条记录",
                            tasks.len()
                        ))
                        .size(12.0)
                        .color(theme.dim),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn(
                            ui,
                            theme,
                            icons,
                            None,
                            "清除已完成",
                            BtnStyle::Secondary,
                            26.0,
                        )
                        .clicked()
                        {
                            state.clear_finished_transfers();
                        }
                    });
                });
                ui.add_space(8.0);
                if tasks.is_empty() {
                    ui.label(
                        RichText::new("暂无上传 / 下载 / 同步任务")
                            .size(12.5)
                            .color(theme.dim),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_transfer_center_list")
                        .max_height(340.0)
                        .show(ui, |ui| {
                            for t in &tasks {
                                let (dot, fg) = match t.state {
                                    TransferTaskState::Running => (theme.accent, theme.accent),
                                    TransferTaskState::Queued => (theme.dim, theme.dim),
                                    TransferTaskState::Done => (GREEN, GREEN),
                                    TransferTaskState::Failed => (RED, RED),
                                    TransferTaskState::Canceled => (theme.dim, theme.dim),
                                };
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
                                let p = ui.painter().clone();
                                p.line_segment(
                                    [
                                        pos2(rect.left(), rect.bottom()),
                                        pos2(rect.right(), rect.bottom()),
                                    ],
                                    Stroke::new(1.0, alpha(theme.dim, 45)),
                                );
                                p.circle_filled(pos2(rect.left() + 10.0, rect.top() + 17.0), 4.0, dot);
                                p.text(
                                    pos2(rect.left() + 22.0, rect.top() + 17.0),
                                    Align2::LEFT_CENTER,
                                    format!("[{}] {} · {}", t.kind, t.title, t.state.label()),
                                    FontId::proportional(12.5),
                                    if t.state == TransferTaskState::Failed { RED } else { theme.text },
                                );
                                let detail = if let Some((done, total)) = t.progress {
                                    format!("{} · {:.0}%（{} / {}）", t.detail, done as f32 / total.max(1) as f32 * 100.0, human_size(done), human_size(total))
                                } else {
                                    t.detail.clone()
                                };
                                let g = ellipsis_galley(ui, &detail, 11.5, fg, rect.width() - 30.0);
                                p.galley(pos2(rect.left() + 22.0, rect.top() + 31.0), g, fg);
                            }
                        });
                }
            });
        if !open {
            state.transfer_panel_open = false;
        }
    }

    // 冲突中心
    if state.conflict_center_open {
        let mut open = true;
        let records = state.conflicts.clone();
        let unresolved = records.iter().filter(|c| !c.resolved).count();
        egui::Window::new("同步冲突中心")
            .id(egui::Id::unique("cloud_conflict_center"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(
                    RichText::new(format!(
                        "未处理 {unresolved} 条 · 冲突副本会保留在同一文件夹中"
                    ))
                    .size(12.0)
                    .color(theme.dim),
                );
                ui.add_space(6.0);
                if records.is_empty() {
                    ui.label(RichText::new("没有同步冲突").size(12.5).color(theme.dim));
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_conflict_center_list")
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for (idx, rec) in records.iter().enumerate() {
                                let (rect, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 62.0),
                                    Sense::hover(),
                                );
                                let p = ui.painter().clone();
                                p.line_segment(
                                    [
                                        pos2(rect.left(), rect.bottom()),
                                        pos2(rect.right(), rect.bottom()),
                                    ],
                                    Stroke::new(1.0, alpha(theme.dim, 45)),
                                );
                                let title = format!(
                                    "冲突副本：{}  {}",
                                    rec.conflict.copy_name,
                                    if rec.resolved { "（已处理）" } else { "" }
                                );
                                p.text(
                                    pos2(rect.left() + 6.0, rect.top() + 15.0),
                                    Align2::LEFT_CENTER,
                                    title,
                                    FontId::proportional(12.5),
                                    if rec.resolved { theme.dim } else { theme.text },
                                );
                                p.text(
                                    pos2(rect.left() + 6.0, rect.top() + 33.0),
                                    Align2::LEFT_CENTER,
                                    format!("原文件 ID：{}", rec.conflict.file_id),
                                    FontId::proportional(10.5),
                                    theme.dim,
                                );
                                ui.scope_builder(
                                    UiBuilder::new().max_rect(Rect::from_min_max(
                                        pos2(rect.right() - 218.0, rect.top() + 8.0),
                                        pos2(rect.right() - 4.0, rect.top() + 38.0),
                                    )),
                                    |ui| {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if !rec.resolved
                                                && btn(
                                                    ui,
                                                    theme,
                                                    icons,
                                                    None,
                                                    "删除副本",
                                                    BtnStyle::DangerSoft,
                                                    24.0,
                                                )
                                                .clicked()
                                            {
                                                state.delete_entry(&rec.conflict.copy_file_id);
                                                state.resolve_conflict(idx);
                                            }
                                            if !rec.resolved
                                                && btn(
                                                    ui,
                                                    theme,
                                                    icons,
                                                    None,
                                                    "打开副本",
                                                    BtnStyle::Secondary,
                                                    24.0,
                                                )
                                                .clicked()
                                            {
                                                state.open_file(&rec.conflict.copy_file_id);
                                            }
                                            if !rec.resolved
                                                && btn(
                                                    ui,
                                                    theme,
                                                    icons,
                                                    None,
                                                    "已处理",
                                                    BtnStyle::Secondary,
                                                    24.0,
                                                )
                                                .clicked()
                                            {
                                                state.resolve_conflict(idx);
                                            }
                                        });
                                    },
                                );
                            }
                        });
                }
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, theme, icons, None, "清除已处理", BtnStyle::Secondary, 30.0)
                        .clicked()
                    {
                        state.clear_resolved_conflicts();
                    }
                });
            });
        if !open {
            state.conflict_center_open = false;
        }
    }

    // 历史版本对比
    if let Some(diff) = state.version_diff.clone() {
        let mut open = true;
        egui::Window::new(format!(
            "版本对比 · r{} → r{}",
            diff.from_rev, diff.to_rev
        ))
        .id(egui::Id::unique("cloud_version_diff"))
        .collapsible(false)
        .resizable(true)
        .default_width(640.0)
        .default_height(420.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&diff.summary).size(12.5).color(theme.accent));
                ui.label(
                    RichText::new("绿色为新增，红色为删除")
                        .size(11.5)
                        .color(theme.dim),
                );
            });
            ui.add_space(6.0);
            egui::ScrollArea::both()
                .id_salt("cloud_version_diff_scroll")
                .auto_shrink([false, false])
                .max_height(340.0)
                .show(ui, |ui| {
                    for line in &diff.lines {
                        let (bg, fg, sign) = match line.kind {
                            DiffKind::Same => (Color32::TRANSPARENT, theme.text, " "),
                            DiffKind::Added => (
                                Color32::from_rgba_unmultiplied(34, 197, 94, 28),
                                Color32::from_rgb(22, 130, 68),
                                "+",
                            ),
                            DiffKind::Removed => (
                                Color32::from_rgba_unmultiplied(239, 68, 68, 26),
                                Color32::from_rgb(190, 58, 58),
                                "-",
                            ),
                        };
                        egui::Frame::new()
                            .fill(bg)
                            .inner_margin(Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{sign} {}", line.text))
                                            .monospace()
                                            .size(12.0)
                                            .color(fg),
                                    )
                                    .wrap(),
                                );
                            });
                    }
                });
        });
        if !open {
            state.version_diff = None;
        }
    }
}

// ---------------------------------------------------------------------------
// 列表内「新建文件夹」行
// ---------------------------------------------------------------------------

/// 列表顶部原地出现的「新建文件 / 新建文件夹」行：图标 + 自动聚焦/全选的名称输入框 +
/// 时间列 + 状态列。回车提交，Esc 取消。
trait InlineRowCols {
    fn inline_size_x(&self) -> f32;
    fn inline_time_x(&self) -> f32;
    fn inline_status_x(&self) -> f32;
}

impl InlineRowCols for DCols {
    fn inline_size_x(&self) -> f32 {
        self.size_x
    }
    fn inline_time_x(&self) -> f32 {
        self.time_x
    }
    fn inline_status_x(&self) -> f32 {
        self.status_x
    }
}

fn new_entry_inline_row<C: InlineRowCols>(
    ui: &mut Ui,
    theme: &Theme,
    _icons: &mut IconCache,
    state: &mut CloudUiState,
    is_dir: bool,
    name: String,
    row_w: f32,
    cols: &C,
) {
    let (rect, row_resp) = ui.allocate_exact_size(vec2(row_w, ROW_H), Sense::hover());
    let pal = DrivePal::new(theme);
    // 整行浅蓝底，明确这是「正在新增」的条目
    ui.painter().rect_filled(rect, 0.0, pal.primary_soft);
    let _ = row_resp;

    // 图标：文件夹 / Markdown 文件（26×26，与普通行一致）
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + D_PAD + 13.0, rect.center().y),
        vec2(26.0, 26.0),
    );
    paint_drive_file_icon(
        ui.painter(),
        icon_rect,
        &pal,
        is_dir,
        if is_dir { "" } else { "新建.md" },
    );

    // 名称输入框：占满名称列（至少 160 宽）
    let box_l = rect.left() + D_PAD + 35.0;
    let box_r = (rect.left() + cols.inline_size_x() - D_PAD).max(box_l + 160.0);
    let box_rect = Rect::from_min_max(
        pos2(box_l, rect.center().y - 13.0),
        pos2(box_r, rect.center().y + 13.0),
    );
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(8), pal.surface);
    let inner = box_rect.shrink2(vec2(8.0, 1.0));

    let mut buf = name;
    let mut submit = false;
    let mut cancel = false;
    let focused;
    {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.style_mut().visuals.weak_text_color = Some(theme.dim);
        let resp = child.add(
            egui::TextEdit::singleline(&mut buf)
                .frame(egui::Frame::NONE)
                .margin(Margin::same(0))
                // 单行输入框默认会在回车时先交出焦点，导致下面判定 `has_focus` 失败、
                // 回车创建不生效；这里关闭内建回车处理，交由本行统一提交。
                .return_key(None)
                .font(FontId::proportional(12.5))
                .text_color(theme.text)
                .min_size(vec2(inner.width(), inner.height()))
                .align(Align2::LEFT_CENTER)
                .desired_width(f32::INFINITY)
                .hint_text(
                    RichText::new(if is_dir {
                        "新建文件夹"
                    } else {
                        "新建文件.md"
                    })
                    .size(12.5)
                    .color(theme.dim),
                ),
        );
        let mut has_focus = resp.has_focus();
        let fresh = if is_dir {
            state.inline.new_folder_fresh
        } else {
            state.inline.new_file_fresh
        };
        if fresh {
            // 打开首帧：聚焦并把默认名称整体选中，直接打字即可替换
            resp.request_focus();
            let id = resp.id;
            let n = buf.chars().count();
            let mut ts = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(n),
            )));
            ts.store(ui.ctx(), id);
            if is_dir {
                state.inline.new_folder_fresh = false;
            } else {
                state.inline.new_file_fresh = false;
            }
            has_focus = true;
        }
        focused = has_focus;
        if (has_focus || resp.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        if has_focus && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
    }
    ui.painter().rect_stroke(
        box_rect,
        CornerRadius::same(7),
        Stroke::new(
            1.0,
            if focused {
                pal.primary
            } else {
                pal.border_strong
            },
        ),
        StrokeKind::Inside,
    );

    // 大小列：—
    ui.painter().text(
        pos2(rect.left() + cols.inline_size_x(), rect.center().y),
        Align2::LEFT_CENTER,
        "–",
        FontId::proportional(12.0),
        pal.secondary,
    );
    // 修改时间列：今天 HH:MM
    let now_text = format!("今天 {}", chrono::Local::now().format("%H:%M"));
    ui.painter().text(
        pos2(rect.left() + cols.inline_time_x(), rect.center().y),
        Align2::LEFT_CENTER,
        now_text,
        FontId::proportional(12.0),
        pal.secondary,
    );
    // 状态列：「新建」小胶囊
    {
        let g = ui.painter().layout_no_wrap(
            "新建".to_string(),
            FontId::proportional(11.0),
            pal.primary,
        );
        let pill = Rect::from_min_size(
            pos2(rect.left() + cols.inline_status_x(), rect.center().y - 10.0),
            vec2(g.size().x + 18.0, 20.0),
        );
        ui.painter()
            .rect_filled(pill, CornerRadius::same(10), pal.primary_soft);
        ui.painter().galley(
            pos2(pill.left() + 9.0, pill.center().y - g.size().y * 0.5),
            g,
            pal.primary,
        );
    }

    // 操作列不再放「创建 / 取消」按钮：回车直接创建，Esc 取消。
    if cancel {
        if is_dir {
            state.inline.new_folder = None;
            state.inline.new_folder_fresh = false;
        } else {
            state.inline.new_file = None;
            state.inline.new_file_fresh = false;
        }
        return;
    }
    if submit {
        let mut trimmed = buf.trim().to_string();
        if !is_dir {
            // 新建文件统一落在 Markdown 扩展名上，便于创建后直接打开
            let lower = trimmed.to_ascii_lowercase();
            if !lower.ends_with(".md") && !lower.ends_with(".markdown") {
                trimmed.push_str(".md");
            }
        }
        let invalid = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case(".md")
            || trimmed.chars().count() > 120
            || trimmed.contains('/')
            || trimmed.contains('\\');
        if invalid {
            // 名称不合法：留在原地让用户修改（与云端校验口径一致）
            if is_dir {
                state.inline.new_folder = Some(buf);
            } else {
                state.inline.new_file = Some(buf);
            }
        } else if is_dir {
            state.create_folder(trimmed);
        } else {
            state.create_file(trimmed);
        }
        return;
    }
    if is_dir {
        state.inline.new_folder = Some(buf);
    } else {
        state.inline.new_file = Some(buf);
    }
}

#[cfg(test)]
mod link_encode_tests {
    use super::encode_link_path;

    #[test]
    fn encode_link_path_preserves_chinese_utf8() {
        let rel = "资料/day03-LangChain与向量数据库.md";
        assert_eq!(encode_link_path(rel), rel);
        assert!(encode_link_path(rel).chars().any(|c| c == '与'));
    }

    #[test]
    fn encode_link_path_escapes_reserved_chars_only() {
        assert_eq!(
            encode_link_path("笔记/a b#c?d%e/中文.md"),
            "笔记/a%20b%23c%3Fd%25e/中文.md"
        );
    }
}
