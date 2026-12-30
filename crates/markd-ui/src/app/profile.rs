//! 「个人中心」页（WPS 风格）：登录后点首页账号胶囊或标题栏头像新开的标签页。
//!
//! 版式、配色、字号与间距按参考网页 1:1 还原（网页 1px ≈ egui 1pt）：
//! 顶部 50px 操作栏 + 下方 264px 左栏 / 右侧主卡片，内容宽最大 1180 居中。
//! 能连真实后端的部分（账号信息、登录设备列表、下线设备、切换/退出账号、
//! 复制账号 ID）已接入；尚无后端接口的项目（签到、卡包、二步验证等）先留位置，
//! 点了给出「功能即将上线」的轻提示。

use super::dialogs::image_insert::paint_soft_shadow;
use super::*;
use egui::{Color32, Pos2, Rect};
use markd_auth::{AccountClient, AuthError, SessionDto};
use std::sync::mpsc::{Receiver, TryRecvError};

// ---- 版式常量（对齐参考网页 CSS） ----
const TOPBAR_H: f32 = 50.0;
const CONTENT_MAX_W: f32 = 1180.0;
const SIDE_PAD: f32 = 20.0;
const LAYOUT_TOP: f32 = 16.0;
const LAYOUT_BOTTOM: f32 = 28.0;
const COL_GAP: f32 = 16.0;
const SIDEBAR_W: f32 = 264.0;
const PANEL_RADIUS: u8 = 14;
const VIP_CARD_H: f32 = 316.0;

/// 右侧主卡片当前页签。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum ProfileTab {
    #[default]
    Benefits,
    Devices,
}

/// 登录设备列表的加载状态。
#[derive(Clone, Debug, PartialEq)]
pub(super) enum SessionsState {
    Idle,
    Loading,
    Loaded(Vec<SessionDto>),
    Error(String),
}

/// 后台任务回传消息。
enum ProfileTask {
    Sessions(Result<Vec<SessionDto>, AuthError>),
    Revoked { id: i64, res: Result<(), AuthError> },
}

/// 个人中心页的 UI 状态（挂在 `MarkdApp::profile`）。
pub(super) struct ProfileUi {
    pub(super) tab: ProfileTab,
    pub(super) sessions: SessionsState,
    /// 当前会话列表对应的账号 id：切账号时据此重置。
    account_id: Option<i64>,
    pending: Option<Receiver<ProfileTask>>,
    revoking: Option<i64>,
}

impl Default for ProfileUi {
    fn default() -> Self {
        Self {
            tab: ProfileTab::Benefits,
            sessions: SessionsState::Idle,
            account_id: None,
            pending: None,
            revoking: None,
        }
    }
}

impl ProfileUi {
    /// 切到个人中心标签时调用（保留上次所在页签）。
    pub(super) fn on_enter(&mut self) {}

    fn reset_for_account(&mut self, id: Option<i64>) {
        if self.account_id != id {
            self.account_id = id;
            self.sessions = SessionsState::Idle;
            self.pending = None;
            self.revoking = None;
        }
    }
}

/// 页面底色（CentralPanel 填充）：浅色 `#f4f5f7`、深色取暗色背景。
pub(super) fn profile_page_color(theme: &Theme) -> Color32 {
    ProfilePalette::new(theme).bg
}

/// 配色板：浅色严格取参考稿色值，深色对应主题深色阶。
#[derive(Clone, Copy)]
struct ProfilePalette {
    dark: bool,
    bg: Color32,
    surface: Color32,
    surface_soft: Color32,
    border: Color32,
    border_soft: Color32,
    text: Color32,
    text_sub: Color32,
    text_muted: Color32,
    blue: Color32,
    blue_soft: Color32,
    icon: Color32,
    arrow_dim: Color32,
    ok_green: Color32,
    warn: Color32,
}

impl ProfilePalette {
    fn new(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                dark: true,
                bg: rgb(24, 26, 30),
                surface: rgb(32, 35, 40),
                surface_soft: rgb(39, 42, 48),
                border: rgb(56, 60, 68),
                border_soft: rgb(47, 50, 57),
                text: rgb(230, 232, 236),
                text_sub: rgb(168, 173, 181),
                text_muted: rgb(128, 133, 142),
                blue: rgb(94, 152, 255),
                blue_soft: rgb(40, 56, 86),
                icon: rgb(160, 166, 176),
                arrow_dim: rgb(104, 109, 118),
                ok_green: rgb(58, 200, 110),
                warn: rgb(232, 160, 80),
            }
        } else {
            Self {
                dark: false,
                bg: rgb(0xf4, 0xf5, 0xf7),
                surface: rgb(0xff, 0xff, 0xff),
                surface_soft: rgb(0xf8, 0xf9, 0xfb),
                border: rgb(0xe8, 0xea, 0xef),
                border_soft: rgb(0xf0, 0xf1, 0xf4),
                text: rgb(0x1f, 0x23, 0x29),
                text_sub: rgb(0x64, 0x6a, 0x73),
                text_muted: rgb(0x8f, 0x95, 0x9e),
                blue: rgb(0x2a, 0x79, 0xff),
                blue_soft: rgb(0xee, 0xf4, 0xff),
                icon: rgb(0x6b, 0x72, 0x80),
                arrow_dim: rgb(0xc2, 0xc6, 0xce),
                ok_green: rgb(0x27, 0xb4, 0x5a),
                warn: rgb(0xe0, 0x8b, 0x18),
            }
        }
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    let fa = a.a() as f32 + (b.a() as f32 - a.a() as f32) * t;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        fa.round().clamp(0.0, 255.0) as u8,
    )
}

// ============================================================================
// 绘图辅助
// ============================================================================

/// 圆角矩形轮廓点（按角度细分），供渐变 Mesh 的扇形三角化使用。
fn rounded_rect_pts(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() * 0.5).min(rect.height() * 0.5).max(0.0);
    let steps = 5;
    let mut pts = Vec::with_capacity(4 * (steps + 1));
    let corners = [
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            std::f32::consts::PI * 1.5,
            std::f32::consts::TAU,
        ),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
    ];
    for (c, a0, a1) in corners {
        for i in 0..=steps {
            let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

fn rect_outline_pts(rect: Rect) -> Vec<Pos2> {
    vec![
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
}

/// 圆角矩形渐变填充：`horizontal=true` 为左→右渐变，否则为左上→右下（CSS 135deg 近似）。
fn paint_gradient(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    c1: Color32,
    c2: Color32,
    horizontal: bool,
) {
    let pts = if radius > 0.0 {
        rounded_rect_pts(rect, radius)
    } else {
        rect_outline_pts(rect)
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), mix(c1, c2, 0.5));
    for p in &pts {
        let t = if horizontal {
            (p.x - rect.left()) / rect.width().max(1.0)
        } else {
            ((p.x - rect.left()) / rect.width().max(1.0)
                + (p.y - rect.top()) / rect.height().max(1.0))
                * 0.5
        };
        mesh.colored_vertex(*p, mix(c1, c2, t));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 三色停靠的横向渐变（安全评分横幅 `linear-gradient(115deg,#eaf2ff,#f5f8ff 58%,#eff4fd)`）。
fn paint_hgradient3(painter: &egui::Painter, rect: Rect, radius: f32, stops: [(f32, Color32); 3]) {
    let pts = rounded_rect_pts(rect, radius);
    let sample = |t: f32| -> Color32 {
        if t <= stops[1].0 {
            let k = ((t - stops[0].0) / (stops[1].0 - stops[0].0).max(1e-4)).clamp(0.0, 1.0);
            mix(stops[0].1, stops[1].1, k)
        } else {
            let k = ((t - stops[1].0) / (stops[2].0 - stops[1].0).max(1e-4)).clamp(0.0, 1.0);
            mix(stops[1].1, stops[2].1, k)
        }
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), sample(0.5));
    for p in &pts {
        let t = (p.x - rect.left()) / rect.width().max(1.0);
        mesh.colored_vertex(*p, sample(t));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 多边形渐变填充（盾牌）：顶点沿对角线方向取色，扇形三角化。
fn paint_poly_gradient(
    painter: &egui::Painter,
    pts: &[Pos2],
    c1: Color32,
    c2: Color32,
    c_mid: Option<Color32>,
) {
    if pts.len() < 3 {
        return;
    }
    let mut min = pts[0];
    let mut max = pts[0];
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in pts {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
        cx += p.x;
        cy += p.y;
    }
    let n_f = pts.len() as f32;
    let center = egui::pos2(cx / n_f, cy / n_f);
    let diag = ((max.x - min.x) + (max.y - min.y)).max(1.0);
    let color_at = |p: Pos2| -> Color32 {
        let t = (((p.x - min.x) + (p.y - min.y)) / diag).clamp(0.0, 1.0);
        match c_mid {
            Some(cm) => {
                if t < 0.5 {
                    mix(c1, cm, t * 2.0)
                } else {
                    mix(cm, c2, (t - 0.5) * 2.0)
                }
            }
            None => mix(c1, c2, t),
        }
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color_at(center));
    for p in pts {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 24 网格图标画笔：`o` 为图标左上角，`s = 尺寸/24`。
struct Pen<'a> {
    p: &'a egui::Painter,
    o: Pos2,
    s: f32,
}

impl<'a> Pen<'a> {
    fn new(p: &'a egui::Painter, rect: Rect) -> Self {
        Self {
            p,
            o: rect.min,
            s: rect.width().min(rect.height()) / 24.0,
        }
    }
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        egui::pos2(self.o.x + x * self.s, self.o.y + y * self.s)
    }
    fn w(&self, w: f32) -> f32 {
        (w * self.s).max(1.0)
    }
    fn line(&self, pts: &[(f32, f32)], color: Color32, w: f32) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p
            .add(egui::Shape::line(v, egui::Stroke::new(self.w(w), color)));
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, stroke_w: f32, color: Color32) {
        let rect = Rect::from_min_size(self.pt(x, y), egui::vec2(w * self.s, h * self.s));
        let cr = ((rect.width().min(rect.height()) * 0.25) + r * self.s).clamp(0.0, 255.0) as u8;
        self.p.rect_stroke(
            rect,
            egui::CornerRadius::same(cr),
            egui::Stroke::new(self.w(stroke_w), color),
            egui::StrokeKind::Inside,
        );
    }
    fn circle(&self, cx: f32, cy: f32, r: f32, stroke_w: f32, color: Color32) {
        self.p.circle_stroke(
            self.pt(cx, cy),
            r * self.s,
            egui::Stroke::new(self.w(stroke_w), color),
        );
    }
    fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: Color32) {
        self.p.circle_filled(self.pt(cx, cy), r * self.s, color);
    }
}

/// 24 网格矢量图标（对齐参考稿的内联 SVG 造型）。
fn paint_icon(painter: &egui::Painter, rect: Rect, name: &str, color: Color32) {
    let pen = Pen::new(painter, rect);
    match name {
        "copy" => {
            pen.rect(9.0, 9.0, 11.0, 11.0, 2.0, 1.8, color);
            pen.line(
                &[
                    (5.0, 15.0),
                    (4.0, 15.0),
                    (4.0, 5.0),
                    (5.0, 4.0),
                    (15.0, 4.0),
                    (15.0, 5.0),
                ],
                color,
                1.8,
            );
        }
        "file_text" => {
            pen.line(&[(14.0, 2.0), (14.0, 8.0), (20.0, 8.0)], color, 1.8);
            pen.line(
                &[
                    (15.0, 2.0),
                    (6.0, 2.0),
                    (4.0, 4.0),
                    (4.0, 20.0),
                    (6.0, 22.0),
                    (18.0, 22.0),
                    (20.0, 20.0),
                    (20.0, 8.0),
                    (14.0, 2.0),
                ],
                color,
                1.8,
            );
            pen.line(&[(8.0, 13.0), (16.0, 13.0)], color, 1.8);
            pen.line(&[(8.0, 17.0), (13.0, 17.0)], color, 1.8);
        }
        "dollar" => {
            pen.circle(12.0, 12.0, 9.5, 1.8, color);
            pen.line(&[(12.0, 6.5), (12.0, 17.5)], color, 1.8);
            pen.line(
                &[
                    (14.6, 9.4),
                    (12.0, 8.2),
                    (9.6, 9.4),
                    (10.4, 11.6),
                    (12.0, 12.0),
                    (13.8, 12.4),
                    (14.6, 14.6),
                    (12.0, 15.8),
                    (9.4, 14.6),
                ],
                color,
                1.6,
            );
        }
        "card" => {
            pen.rect(3.5, 6.0, 17.0, 12.0, 2.2, 1.8, color);
            pen.line(&[(3.5, 10.0), (20.5, 10.0)], color, 1.8);
            pen.fill_circle(7.2, 14.2, 1.0, color);
        }
        "star" => {
            let mut pts = Vec::new();
            for i in 0..10 {
                let r = if i % 2 == 0 { 9.2 } else { 4.0 };
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                pts.push((12.0 + r * a.cos(), 12.0 + r * a.sin()));
            }
            pen.line(&pts, color, 1.7);
        }
        "download" => {
            pen.line(
                &[
                    (4.0, 15.0),
                    (4.0, 19.0),
                    (6.0, 21.0),
                    (18.0, 21.0),
                    (20.0, 19.0),
                    (20.0, 15.0),
                ],
                color,
                1.8,
            );
            pen.line(&[(12.0, 3.0), (12.0, 15.0)], color, 1.8);
            pen.line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)], color, 1.8);
        }
        "coin" => {
            pen.circle(12.0, 12.0, 9.0, 1.8, color);
            pen.circle(12.0, 12.0, 5.2, 1.6, color);
        }
        "calendar" => {
            pen.rect(4.0, 5.0, 16.0, 15.0, 2.2, 1.8, color);
            pen.line(&[(4.0, 10.0), (20.0, 10.0)], color, 1.8);
            pen.line(&[(8.0, 3.0), (8.0, 6.0)], color, 1.8);
            pen.line(&[(16.0, 3.0), (16.0, 6.0)], color, 1.8);
            pen.line(&[(8.0, 14.0), (11.0, 17.0), (16.0, 12.5)], color, 1.8);
        }
        "medal" => {
            pen.circle(12.0, 9.0, 6.0, 1.8, color);
            pen.line(
                &[
                    (8.0, 14.0),
                    (6.5, 22.0),
                    (12.0, 19.0),
                    (17.5, 22.0),
                    (16.0, 14.0),
                ],
                color,
                1.8,
            );
            pen.circle(12.0, 9.0, 2.2, 1.4, color);
        }
        "users" => {
            pen.circle(9.0, 8.0, 3.4, 1.8, color);
            pen.line(
                &[
                    (2.6, 20.0),
                    (3.4, 16.6),
                    (6.0, 14.6),
                    (12.0, 14.6),
                    (14.6, 16.6),
                    (15.4, 20.0),
                ],
                color,
                1.8,
            );
            pen.circle(17.0, 9.0, 2.6, 1.6, color);
            pen.line(
                &[(16.4, 14.8), (18.4, 14.8), (20.8, 16.6), (21.4, 19.4)],
                color,
                1.6,
            );
        }
        "shield" => {
            pen.line(
                &[
                    (12.0, 3.0),
                    (19.0, 6.0),
                    (19.0, 12.0),
                    (17.2, 16.0),
                    (12.0, 21.0),
                    (6.8, 16.0),
                    (5.0, 12.0),
                    (5.0, 6.0),
                    (12.0, 3.0),
                ],
                color,
                1.8,
            );
            pen.line(&[(8.6, 12.0), (11.0, 14.4), (15.6, 9.6)], color, 1.8);
        }
        "cloud" => {
            pen.line(
                &[
                    (6.5, 18.5),
                    (18.0, 18.5),
                    (20.6, 16.0),
                    (20.0, 12.6),
                    (17.4, 10.6),
                    (15.4, 11.0),
                    (13.8, 6.6),
                    (10.2, 5.2),
                    (6.8, 7.0),
                    (5.8, 10.4),
                    (3.8, 12.0),
                    (3.4, 15.6),
                    (6.5, 18.5),
                ],
                color,
                1.8,
            );
        }
        "wallet" => {
            pen.rect(3.5, 6.0, 17.0, 13.0, 2.4, 1.8, color);
            pen.line(
                &[(16.5, 11.4), (20.5, 11.4), (20.5, 14.6), (16.5, 14.6)],
                color,
                1.8,
            );
            pen.fill_circle(17.2, 13.0, 1.0, color);
        }
        "ticket" => {
            pen.line(
                &[
                    (4.0, 3.0),
                    (10.0, 3.0),
                    (12.0, 7.0),
                    (14.0, 3.0),
                    (20.0, 3.0),
                    (20.0, 13.0),
                    (12.0, 21.0),
                    (4.0, 13.0),
                    (4.0, 3.0),
                ],
                color,
                1.8,
            );
            pen.line(&[(12.0, 11.0), (12.0, 15.0)], color, 1.8);
            pen.line(&[(10.0, 13.0), (14.0, 13.0)], color, 1.8);
        }
        "switch" => {
            pen.line(
                &[
                    (16.0, 4.0),
                    (19.0, 4.0),
                    (21.0, 6.0),
                    (21.0, 18.0),
                    (19.0, 20.0),
                    (16.0, 20.0),
                ],
                color,
                1.8,
            );
            pen.line(&[(9.0, 12.0), (21.0, 12.0)], color, 1.8);
            pen.line(&[(13.0, 8.0), (9.0, 12.0), (13.0, 16.0)], color, 1.8);
        }
        "logout" => {
            pen.line(
                &[
                    (9.0, 4.0),
                    (5.0, 4.0),
                    (4.0, 6.0),
                    (4.0, 18.0),
                    (5.0, 20.0),
                    (9.0, 20.0),
                ],
                color,
                1.8,
            );
            pen.line(&[(9.0, 12.0), (21.0, 12.0)], color, 1.8);
            pen.line(&[(16.0, 8.0), (20.0, 12.0), (16.0, 16.0)], color, 1.8);
        }
        "fresh" => {
            // 刷新：环形箭头
            let pts: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + i as f32 / 20.0 * std::f32::consts::PI * 1.55;
                    (12.0 + 8.2 * a.cos(), 12.0 + 8.2 * a.sin())
                })
                .collect();
            pen.line(&pts, color, 1.8);
            pen.line(&[(17.0, 3.0), (20.2, 7.5), (15.0, 8.4)], color, 1.8);
        }
        "check_circle" => {
            pen.fill_circle(12.0, 12.0, 10.0, color);
            pen.line(
                &[(7.2, 12.4), (10.6, 15.8), (17.0, 8.8)],
                Color32::WHITE,
                2.2,
            );
        }
        _ => {
            pen.circle(12.0, 12.0, 8.0, 1.8, color);
        }
    }
}

/// 小右尖括号（`>`），参考稿里链接与菜单右侧的箭头。
fn paint_chevron(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let w = size * 0.30;
    let h = size * 0.5;
    let pts = vec![
        egui::pos2(center.x - w * 0.5, center.y - h),
        egui::pos2(center.x + w * 0.5, center.y),
        egui::pos2(center.x - w * 0.5, center.y + h),
    ];
    painter.add(egui::Shape::line(pts, egui::Stroke::new(1.4, color)));
}

/// 画一行文字（左上角对齐），返回占用矩形。
fn text_at(
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
) -> Rect {
    let g = painter.layout_no_wrap(text.to_string(), font, color);
    let size = g.size();
    painter.galley(pos, g, color);
    Rect::from_min_size(pos, size)
}

/// 文字宽度（不绘制）。
fn measure(painter: &egui::Painter, text: &str, font: egui::FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

/// 垂直居中落在一行里：`cy` 为中线。
fn text_vcenter(
    painter: &egui::Painter,
    x: f32,
    cy: f32,
    text: &str,
    font: egui::FontId,
    color: Color32,
) -> Rect {
    let g = painter.layout_no_wrap(text.to_string(), font, color);
    let size = g.size();
    let pos = egui::pos2(x, cy - size.y * 0.5 + 0.5);
    painter.galley(pos, g, color);
    Rect::from_min_size(pos, size)
}

/// 居中对齐文字（`center` 为文字中线）。
fn text_centered(
    painter: &egui::Painter,
    center: Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
) {
    let g = painter.layout_no_wrap(text.to_string(), font, color);
    let size = g.size();
    painter.galley(
        egui::pos2(center.x - size.x * 0.5, center.y - size.y * 0.5 + 0.5),
        g,
        color,
    );
}

fn font(size: f32) -> egui::FontId {
    egui::FontId::proportional(size)
}

fn bold_font(theme: &Theme, size: f32, color: Color32) -> egui::FontId {
    theme.bold_fmt(size, color).font_id
}

/// 账号头像（42px 圆）：白底 + 主题色外环 + 蓝色渐变内圆 + 首字。
fn paint_avatar(
    painter: &egui::Painter,
    rect: Rect,
    pal: &ProfilePalette,
    theme: &Theme,
    initial: &str,
) {
    let c = rect.center();
    let r = rect.width() * 0.5;
    painter.circle_filled(c, r, pal.surface);
    painter.circle_stroke(
        c,
        r,
        egui::Stroke::new(
            1.5,
            if pal.dark {
                rgb(70, 75, 84)
            } else {
                rgb(0xec, 0xee, 0xf2)
            },
        ),
    );
    let inner = r - 3.5;
    let ring = rounded_rect_pts(
        Rect::from_center_size(c, egui::vec2(inner * 2.0, inner * 2.0)),
        inner,
    );
    let c1 = if pal.dark {
        rgb(76, 126, 232)
    } else {
        rgb(0x5b, 0x9c, 0xff)
    };
    let c2 = if pal.dark {
        rgb(50, 86, 180)
    } else {
        rgb(0x2a, 0x6f, 0xf0)
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, mix(c1, c2, 0.5));
    for p in &ring {
        let t = ((p.y - (c.y - inner)) / (inner * 2.0)).clamp(0.0, 1.0);
        mesh.colored_vertex(*p, mix(c1, c2, t));
    }
    let n = ring.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
    text_centered(
        painter,
        c,
        initial,
        bold_font(theme, 16.0, Color32::WHITE),
        Color32::WHITE,
    );
}

/// 金色/粉紫六边形徽章（Markd 天使会员 / Markd 终身会员）。
fn paint_badge(painter: &egui::Painter, rect: Rect, lifetime: bool) {
    let hex = |x: f32, y: f32| -> Pos2 {
        let s = rect.width() / 32.0;
        egui::pos2(rect.min.x + x * s, rect.min.y + y * s)
    };
    let outer: Vec<Pos2> = [
        (16.0, 0.5),
        (30.5, 8.5),
        (30.5, 25.5),
        (16.0, 33.5),
        (1.5, 25.5),
        (1.5, 8.5),
    ]
    .iter()
    .map(|&(x, y)| hex(x, y))
    .collect();
    let inner: Vec<Pos2> = [
        (16.0, 3.4),
        (27.6, 9.9),
        (27.6, 24.1),
        (16.0, 30.6),
        (4.4, 24.1),
        (4.4, 9.9),
    ]
    .iter()
    .map(|&(x, y)| hex(x, y))
    .collect();
    if lifetime {
        paint_poly_gradient(
            painter,
            &outer,
            rgb(0xff, 0x62, 0xa6),
            rgb(0x6d, 0x4c, 0xe0),
            Some(rgb(0xc8, 0x4b, 0xd8)),
        );
        let mut v = inner.clone();
        v.push(inner[0]);
        painter.add(egui::Shape::line(
            v,
            egui::Stroke::new(1.0, rgba(255, 255, 255, 0.55)),
        ));
        let gem: Vec<Pos2> = [(16.0, 9.0), (23.0, 16.6), (16.0, 26.0), (9.0, 16.6)]
            .iter()
            .map(|&(x, y)| hex(x, y))
            .collect();
        painter.add(egui::Shape::convex_polygon(
            gem,
            rgba(255, 255, 255, 0.94),
            egui::Stroke::NONE,
        ));
        let facet: Vec<Pos2> = [(16.0, 9.0), (23.0, 16.6), (16.0, 14.2)]
            .iter()
            .map(|&(x, y)| hex(x, y))
            .collect();
        painter.add(egui::Shape::convex_polygon(
            facet,
            rgba(255, 196, 224, 0.85),
            egui::Stroke::NONE,
        ));
    } else {
        paint_poly_gradient(
            painter,
            &outer,
            rgb(0xff, 0xb8, 0x45),
            rgb(0xd9, 0x7a, 0x16),
            None,
        );
        let mut v = inner.clone();
        v.push(inner[0]);
        painter.add(egui::Shape::line(
            v,
            egui::Stroke::new(1.0, rgba(255, 236, 200, 0.75)),
        ));
        let m_pts: Vec<Pos2> = [
            (10.0, 11.5),
            (16.0, 20.0),
            (22.0, 11.5),
            (19.2, 11.5),
            (16.0, 15.6),
            (12.8, 11.5),
        ]
        .iter()
        .map(|&(x, y)| hex(x, y))
        .collect();
        painter.add(egui::Shape::convex_polygon(
            m_pts,
            rgb(0xff, 0xf6, 0xe6),
            egui::Stroke::NONE,
        ));
    }
}

/// 账号与设备页顶部的盾牌插画（约 130×120）。
fn paint_shield(painter: &egui::Painter, rect: Rect) {
    let sx = rect.width() / 130.0;
    let sy = rect.height() / 120.0;
    let at = |x: f32, y: f32| egui::pos2(rect.min.x + x * sx, rect.min.y + y * sy);

    // 轨道椭圆（-18° 旋转）
    let rot = (-18f32).to_radians();
    let orbit: Vec<Pos2> = (0..=64)
        .map(|i| {
            let t = i as f32 / 64.0 * std::f32::consts::TAU;
            let dx = 56.0 * t.cos();
            let dy = 16.0 * t.sin();
            let rx = 66.0 + dx * rot.cos() - dy * rot.sin();
            let ry = 60.0 + dx * rot.sin() + dy * rot.cos();
            at(rx, ry)
        })
        .collect();
    painter.add(egui::Shape::line(
        orbit,
        egui::Stroke::new(2.0 * sx, rgba(0x9c, 0xbc, 0xff, 0.65)),
    ));

    // 盾牌轮廓（可横向/纵向偏移，用于背面与正面）
    let shield_pts = |ox: f32, oy: f32| -> Vec<Pos2> {
        let mut v = Vec::new();
        v.push(at(65.0 + ox, 12.0 + oy));
        v.push(at(96.0 + ox, 22.0 + oy));
        v.push(at(96.0 + ox, 54.0 + oy));
        let quad = |v: &mut Vec<Pos2>, p0: (f32, f32), c: (f32, f32), p1: (f32, f32)| {
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                let x = (1.0 - t) * (1.0 - t) * p0.0 + 2.0 * (1.0 - t) * t * c.0 + t * t * p1.0;
                let y = (1.0 - t) * (1.0 - t) * p0.1 + 2.0 * (1.0 - t) * t * c.1 + t * t * p1.1;
                v.push(at(x + ox, y + oy));
            }
        };
        quad(&mut v, (96.0, 54.0), (95.0, 80.0), (65.0, 98.0));
        quad(&mut v, (65.0, 98.0), (35.0, 80.0), (34.0, 54.0));
        v.push(at(34.0 + ox, 22.0 + oy));
        v
    };

    // 背面（右上偏移的深色片）
    let back = shield_pts(10.0, 6.0);
    painter.add(egui::Shape::convex_polygon(
        back,
        rgba(0x36, 0x63, 0xc8, 0.55),
        egui::Stroke::NONE,
    ));

    // 正面渐变
    let front = shield_pts(0.0, 0.0);
    paint_poly_gradient(
        painter,
        &front,
        rgb(0x74, 0xac, 0xff),
        rgb(0x23, 0x53, 0xc8),
        None,
    );

    // 内圈描边
    let inner: Vec<Pos2> = [
        (65.0, 21.0),
        (87.0, 28.0),
        (87.0, 54.0),
        (84.0, 70.0),
        (65.0, 85.0),
        (46.0, 70.0),
        (43.0, 54.0),
        (43.0, 28.0),
        (65.0, 21.0),
    ]
    .iter()
    .map(|&(x, y)| at(x, y))
    .collect();
    painter.add(egui::Shape::line(
        inner,
        egui::Stroke::new(1.4 * sx, rgba(255, 255, 255, 0.38)),
    ));

    // 对勾
    let check: Vec<Pos2> = [(49.0, 50.0), (60.0, 61.5), (83.0, 37.0)]
        .iter()
        .map(|&(x, y)| at(x, y))
        .collect();
    painter.add(egui::Shape::line(
        check,
        egui::Stroke::new(5.6 * sx, Color32::WHITE),
    ));

    // 高光点
    painter.circle_filled(at(26.0, 22.0), 2.4 * sx, rgba(0xa9, 0xc6, 255, 0.9));
    painter.circle_filled(at(112.0, 88.0), 1.8 * sx, rgba(0x9c, 0xbc, 0xff, 0.75));
}

/// 格式化 RFC3339 时间为本地 `YYYY-MM-DD HH:MM`。
fn fmt_local_time(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| s.to_string())
}

/// 距注册时间的天数（≥0），解析失败返回 None。
fn days_since(s: &str) -> Option<i64> {
    let t = chrono::DateTime::parse_from_rfc3339(s).ok()?;
    let d = chrono::Utc::now().signed_duration_since(t.with_timezone(&chrono::Utc));
    Some(d.num_days().max(0))
}

// ---- 静态文案数据 ----

const QUICK_ITEMS: &[(&str, &str)] = &[
    ("file_text", "订单/发票"),
    ("dollar", "续费管理"),
    ("wallet", "我的卡包"),
];

/// 左侧菜单：(图标, 标题, 副标题, 占位 key)
const MENU_ITEMS: &[(&str, &str, &str)] = &[
    ("star", "我的会员", "免费领会员福利"),
    ("download", "我的资源", "使用记录"),
    ("coin", "我的积分", "查看积分余额"),
    ("calendar", "我的签到", "领取奖励"),
    ("medal", "我的勋章", "已获得 0 枚勋章"),
    ("users", "我的联系人", "去管理"),
    ("shield", "我的认证", "查看认证"),
];

const ANGEL_FEATURES: &[(&str, &str)] = &[
    ("PDF转换与编辑", "不限"),
    ("图片编辑功能", "不限"),
    ("个人云空间", "365G"),
    ("海量素材与模板", "享有"),
    ("全文翻译", "100页/31天"),
];

const LIFETIME_FEATURES: &[(&str, &str)] = &[
    ("PDF转换与编辑", "不限"),
    ("图片编辑功能", "不限"),
    ("个人云空间", "1T"),
    ("海量素材与模板", "享有"),
    ("全文翻译", "500页/31天"),
    ("AI排版", "不限"),
];

const SERVICES: &[(&str, &str)] = &[
    ("shield", "会员中心"),
    ("file_text", "订单/发票"),
    ("ticket", "资源券"),
    ("card", "续费管理"),
];

/// 页内动作：绘制完成后统一处理（避免持借用期间改状态）。
enum ProfileAction {
    None,
    Toast(String),
    CopyId(String),
    SwitchAccount,
    Logout,
    RefreshSessions,
    Revoke(i64),
}

impl MarkdApp {
    fn profile_account_id(&self) -> Option<i64> {
        self.account.account.as_ref().map(|a| a.user.id)
    }

    /// 轮询后台请求（拉取登录设备、下线设备），并在进入「账号与设备」页时自动加载。
    pub(super) fn profile_poll(&mut self, ctx: &egui::Context) {
        let uid = self.profile_account_id();
        self.profile.reset_for_account(uid);

        let mut finished: Vec<ProfileTask> = Vec::new();
        if let Some(rx) = &self.profile.pending {
            loop {
                match rx.try_recv() {
                    Ok(task) => finished.push(task),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => break,
                }
            }
        }
        if !finished.is_empty() {
            self.profile.pending = None;
        }
        for task in finished {
            match task {
                ProfileTask::Sessions(Ok(list)) => {
                    self.profile.sessions = SessionsState::Loaded(list);
                }
                ProfileTask::Sessions(Err(e)) => {
                    if e.is_unauthorized() {
                        self.account.clear_session();
                        self.close_profile_tab_if_open();
                        self.account.open_login();
                        self.notify(ctx, "登录状态已失效，请重新登录".to_string());
                    } else {
                        self.profile.sessions = SessionsState::Error(e.to_string());
                    }
                }
                ProfileTask::Revoked { id, res } => {
                    self.profile.revoking = None;
                    match res {
                        Ok(()) => {
                            self.notify(ctx, "已下线该设备".to_string());
                            if let SessionsState::Loaded(list) = &mut self.profile.sessions {
                                list.retain(|s| s.id != id);
                            }
                        }
                        Err(e) if e.is_unauthorized() => {
                            self.account.clear_session();
                            self.close_profile_tab_if_open();
                            self.account.open_login();
                            self.notify(ctx, "登录状态已失效，请重新登录".to_string());
                        }
                        Err(e) => {
                            self.notify(ctx, format!("下线失败：{e}"));
                        }
                    }
                }
            }
        }

        // 自动加载：个人中心正在显示「账号与设备」且登录态可用但还没拉过。
        let showing_devices = self.profile_page_active() && self.profile.tab == ProfileTab::Devices;
        if showing_devices
            && self.profile.sessions == SessionsState::Idle
            && self.profile.pending.is_none()
            && self.profile.revoking.is_none()
            && self.profile_account_id().is_some()
        {
            self.spawn_profile_sessions(ctx);
        }
    }

    fn spawn_profile_sessions(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        self.profile.sessions = SessionsState::Loading;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-profile-sessions".into())
            .spawn(move || {
                let res = client.sessions(&token);
                let _ = tx.send(ProfileTask::Sessions(res));
                ctx.request_repaint();
            });
        self.profile.pending = Some(rx);
    }

    fn spawn_profile_revoke(&mut self, ctx: &egui::Context, id: i64) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        if self.profile.revoking.is_some() || self.profile.pending.is_some() {
            return;
        }
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        self.profile.revoking = Some(id);
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-profile-revoke".into())
            .spawn(move || {
                let res = client.revoke_session(&token, id);
                let _ = tx.send(ProfileTask::Revoked { id, res });
                ctx.request_repaint();
            });
        self.profile.pending = Some(rx);
    }

    /// 个人中心页：顶部操作栏 + 可滚动主体。
    pub(super) fn profile_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
    ) -> Option<HomeAction> {
        let pal = ProfilePalette::new(&self.theme);
        let avail = ui.available_rect_before_wrap();
        let top_rect = Rect::from_min_size(avail.min, egui::vec2(avail.width(), TOPBAR_H));
        ui.allocate_space(egui::vec2(avail.width(), TOPBAR_H));

        let mut action = ProfileAction::None;

        // ---- 顶部操作栏 ----
        {
            let p = ui.painter();
            p.rect_filled(top_rect, 0.0, pal.surface);
            p.hline(
                top_rect.x_range(),
                top_rect.bottom() - 0.5,
                egui::Stroke::new(1.0, pal.border),
            );
            let cw = CONTENT_MAX_W.min((top_rect.width() - SIDE_PAD * 2.0).max(200.0));
            let x0 = top_rect.left() + (top_rect.width() - cw) * 0.5;
            text_vcenter(
                p,
                x0,
                top_rect.center().y,
                "个人中心",
                bold_font(&self.theme, 15.0, pal.text),
                pal.text,
            );

            // 右侧操作：签到 / 切换账号 / 退出账号
            let ops: [(&str, &str, &str); 3] = [
                ("calendar", "签到", "sign"),
                ("switch", "切换账号", "switch"),
                ("logout", "退出账号", "logout"),
            ];
            let op_font = font(12.5);
            let mut widths = [0.0f32; 3];
            for (i, (_, label, _)) in ops.iter().enumerate() {
                widths[i] = 14.0 + 6.0 + measure(p, label, op_font.clone());
            }
            let total_w = widths.iter().sum::<f32>() + 26.0 * 2.0;
            let mut ox = x0 + cw - total_w;
            for (i, (icon, label, key)) in ops.iter().enumerate() {
                let rect = Rect::from_min_size(
                    egui::pos2(ox, top_rect.center().y - 14.0),
                    egui::vec2(widths[i], 28.0),
                );
                let resp = ui
                    .interact(
                        rect,
                        ui.make_persistent_id(("profile_top", *key)),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let hovered = resp.hovered();
                let color = if i == 0 {
                    if hovered { pal.blue } else { pal.warn }
                } else if hovered {
                    pal.blue
                } else {
                    pal.text_sub
                };
                let painter = ui.painter();
                let icon_rect = Rect::from_min_size(
                    egui::pos2(ox, top_rect.center().y - 7.5),
                    egui::vec2(15.0, 15.0),
                );
                paint_icon(painter, icon_rect, icon, color);
                let f = if i == 0 {
                    bold_font(&self.theme, 12.5, color)
                } else {
                    font(12.5)
                };
                text_vcenter(
                    painter,
                    ox + 14.0 + 6.0,
                    top_rect.center().y,
                    label,
                    f,
                    color,
                );
                if resp.clicked() {
                    action = match i {
                        0 => ProfileAction::Toast("每日签到功能即将上线".into()),
                        1 => ProfileAction::SwitchAccount,
                        _ => ProfileAction::Logout,
                    };
                }
                ox += widths[i] + 26.0;
            }
        }

        // ---- 主体 ----
        let Some(stored) = self.account.account.clone() else {
            self.profile_view_signed_out(ui, &pal);
            return None;
        };
        let user = stored.user.clone();
        let tab = self.profile.tab;
        let sessions = self.profile.sessions.clone();
        let revoking = self.profile.revoking;

        egui::ScrollArea::vertical()
            .id_salt("markd_profile_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let vw = ui.available_width();
                let cw = CONTENT_MAX_W.min((vw - SIDE_PAD * 2.0).max(360.0));
                let start_x = ui.cursor().min.x + (vw - cw) * 0.5;
                let content_start = ui.cursor().min.y;
                let top = content_start + LAYOUT_TOP;

                let main_w = cw - SIDEBAR_W - COL_GAP;
                let main_x = start_x + SIDEBAR_W + COL_GAP;

                let sb_bottom = self.profile_draw_sidebar(
                    ui,
                    &pal,
                    egui::pos2(start_x, top),
                    &user,
                    &mut action,
                );
                let main_bottom = if tab == ProfileTab::Benefits {
                    self.profile_draw_benefits(
                        ui,
                        &pal,
                        egui::pos2(main_x, top),
                        main_w,
                        &mut action,
                    )
                } else {
                    self.profile_draw_devices(
                        ui,
                        &pal,
                        egui::pos2(main_x, top),
                        main_w,
                        &user,
                        &sessions,
                        revoking,
                        &mut action,
                    )
                };
                let bottom = sb_bottom.max(main_bottom) + LAYOUT_BOTTOM;
                ui.allocate_space(egui::vec2(vw, (bottom - content_start).max(10.0)));
            });

        // ---- 统一处理动作 ----
        match action {
            ProfileAction::None => {}
            ProfileAction::Toast(msg) => self.notify(ctx, msg),
            ProfileAction::CopyId(id) => {
                ctx.copy_text(id.clone());
                self.notify(ctx, format!("已复制账号 ID：{id}"));
            }
            ProfileAction::SwitchAccount => {
                self.account.open_login();
            }
            ProfileAction::Logout => {
                self.account.logout(ctx);
                self.close_profile_tab_if_open();
            }
            ProfileAction::RefreshSessions => {
                self.profile.sessions = SessionsState::Idle;
                self.profile.pending = None;
                self.profile.revoking = None;
            }
            ProfileAction::Revoke(id) => self.spawn_profile_revoke(ctx, id),
        }
        None
    }

    /// 未登录 / 登录态失效时的占位：居中卡片 +「去登录」。
    fn profile_view_signed_out(&mut self, ui: &mut egui::Ui, pal: &ProfilePalette) {
        let avail = ui.available_rect_before_wrap();
        let c = avail.center();
        let card = Rect::from_center_size(c, egui::vec2(380.0, 210.0));
        let p = ui.painter();
        paint_soft_shadow(
            p,
            card,
            14,
            rgba(0, 0, 0, if pal.dark { 0.35 } else { 0.06 }),
            3.0,
            12.0,
        );
        p.rect_filled(card, egui::CornerRadius::same(14), pal.surface);
        p.rect_stroke(
            card,
            egui::CornerRadius::same(14),
            egui::Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
        paint_icon(
            p,
            Rect::from_center_size(egui::pos2(c.x, card.top() + 46.0), egui::vec2(34.0, 34.0)),
            "shield",
            pal.blue,
        );
        text_centered(
            p,
            egui::pos2(c.x, card.top() + 86.0),
            "尚未登录或登录状态已失效",
            bold_font(&self.theme, 15.0, pal.text),
            pal.text,
        );
        text_centered(
            p,
            egui::pos2(c.x, card.top() + 110.0),
            "登录后可查看会员权益、云空间与登录设备管理",
            font(12.0),
            pal.text_muted,
        );
        let btn = Rect::from_center_size(
            egui::pos2(c.x, card.bottom() - 40.0),
            egui::vec2(120.0, 34.0),
        );
        let resp = ui
            .interact(
                btn,
                ui.make_persistent_id("profile_login_btn"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let c1 = if resp.hovered() {
            rgb(0x4a, 0x90, 0xff)
        } else {
            rgb(0x3b, 0x8b, 0xff)
        };
        let c2 = if resp.hovered() {
            rgb(0x2c, 0x76, 0xff)
        } else {
            rgb(0x1d, 0x6d, 0xff)
        };
        paint_gradient(ui.painter(), btn, 8.0, c1, c2, true);
        text_centered(
            ui.painter(),
            btn.center(),
            "去登录",
            bold_font(&self.theme, 13.0, Color32::WHITE),
            Color32::WHITE,
        );
        if resp.clicked() {
            self.account.open_login();
        }
    }

    // ------------------------------------------------------------------------
    // 左侧栏
    // ------------------------------------------------------------------------
    fn profile_draw_sidebar(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        origin: egui::Pos2,
        user: &markd_auth::UserDto,
        action: &mut ProfileAction,
    ) -> f32 {
        let x0 = origin.x;
        let y0 = origin.y;
        let p = ui.painter().clone();

        // 高度：18 + 头像块 58 + 会员横幅 64 + 快捷行 48 + 分隔 2 + 陪伴 53 + 云空间 ~92 + 菜单 8+7*42 + 底 20
        let h = 18.0
            + 58.0
            + 64.0
            + 48.0
            + 2.0
            + 53.0
            + 16.0
            + 34.0
            + 11.0
            + 31.0
            + 10.0
            + 8.0
            + 8.0
            + 7.0 * 42.0
            + 20.0;
        let card = Rect::from_min_size(egui::pos2(x0, y0), egui::vec2(SIDEBAR_W, h));
        paint_soft_shadow(
            &p,
            card,
            PANEL_RADIUS,
            rgba(0, 0, 0, if pal.dark { 0.30 } else { 0.025 }),
            2.0,
            8.0,
        );
        p.rect_filled(card, egui::CornerRadius::same(PANEL_RADIUS), pal.surface);
        p.rect_stroke(
            card,
            egui::CornerRadius::same(PANEL_RADIUS),
            egui::Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );

        let pad_x = 14.0;
        let cx0 = x0 + pad_x;
        let cx1 = x0 + SIDEBAR_W - pad_x;
        let mut y = y0 + 18.0;

        // ---- 账号信息：头像 + 昵称 + 账号 ID ----
        let avatar = Rect::from_min_size(egui::pos2(cx0 + 4.0, y), egui::vec2(42.0, 42.0));
        paint_avatar(&p, avatar, pal, &self.theme, &user.initial());
        let name = user.display_name().to_string();
        text_at(
            &p,
            egui::pos2(avatar.right() + 11.0, y + 3.0),
            &name,
            bold_font(&self.theme, 14.0, pal.text),
            pal.text,
        );
        let id_str = user.id.to_string();
        let id_text = format!("个人账号 ID：{id_str}");
        let id_rect = text_at(
            &p,
            egui::pos2(avatar.right() + 11.0, y + 25.0),
            &id_text,
            font(10.5),
            pal.text_muted,
        );
        let copy_rect = Rect::from_min_size(
            egui::pos2(id_rect.right() + 4.0, id_rect.center().y - 5.5),
            egui::vec2(11.0, 11.0),
        );
        paint_icon(&p, copy_rect, "copy", pal.text_muted);
        let copy_hit = Rect::from_min_size(
            egui::pos2(id_rect.left() - 4.0, id_rect.top() - 4.0),
            egui::vec2(
                copy_rect.right() - id_rect.left() + 8.0,
                id_rect.height() + 8.0,
            ),
        );
        let resp = ui
            .interact(
                copy_hit,
                ui.make_persistent_id("profile_copy_id"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("复制账号 ID");
        if resp.hovered() {
            paint_icon(ui.painter(), copy_rect, "copy", pal.blue);
        }
        if resp.clicked() {
            *action = ProfileAction::CopyId(id_str.clone());
        }
        y += 42.0 + 16.0;

        // ---- 会员状态横幅 ----
        let banner =
            Rect::from_min_size(egui::pos2(cx0 + 2.0, y), egui::vec2(cx1 - cx0 - 4.0, 52.0));
        p.rect_filled(banner, egui::CornerRadius::same(10), pal.surface_soft);
        p.rect_stroke(
            banner,
            egui::CornerRadius::same(10),
            egui::Stroke::new(1.0, pal.border_soft),
            egui::StrokeKind::Inside,
        );
        text_at(
            &p,
            egui::pos2(banner.left() + 10.0, banner.top() + 8.0),
            "Markd 超级会员",
            bold_font(&self.theme, 14.0, pal.text),
            pal.text,
        );
        let expire_rect = Rect::from_min_size(
            egui::pos2(banner.left() + 10.0, banner.top() + 30.0),
            egui::vec2(44.0, 16.0),
        );
        p.rect_stroke(
            expire_rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(
                1.0,
                if pal.dark {
                    rgb(84, 88, 96)
                } else {
                    rgb(0xd9, 0xdc, 0xe2)
                },
            ),
            egui::StrokeKind::Inside,
        );
        text_centered(
            &p,
            expire_rect.center(),
            "已过期",
            font(9.5),
            pal.text_muted,
        );
        let renew = Rect::from_min_size(
            egui::pos2(expire_rect.right() + 8.0, banner.top() + 28.5),
            egui::vec2(56.0, 19.0),
        );
        let renew_resp = ui
            .interact(
                renew,
                ui.make_persistent_id("profile_renew"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let (r1, r2) = if renew_resp.hovered() {
            (rgb(0xff, 0xac, 0x3e), rgb(0xfa, 0x8a, 0x24))
        } else {
            (rgb(0xff, 0x9f, 0x2e), rgb(0xf0, 0x7c, 0x16))
        };
        paint_gradient(ui.painter(), renew, 6.0, r1, r2, false);
        text_centered(
            ui.painter(),
            renew.center(),
            "立即续费",
            bold_font(&self.theme, 10.5, Color32::WHITE),
            Color32::WHITE,
        );
        if renew_resp.clicked() {
            *action = ProfileAction::Toast("续费功能即将上线".into());
        }
        y += 52.0 + 12.0;

        // ---- 快捷入口 3 列 ----
        let row_top = y;
        let col_w = (cx1 - cx0) / 3.0;
        for (i, (icon, label)) in QUICK_ITEMS.iter().enumerate() {
            let item_rect = Rect::from_min_size(
                egui::pos2(cx0 + col_w * i as f32, row_top),
                egui::vec2(col_w, 46.0),
            );
            let resp = ui
                .interact(
                    item_rect,
                    ui.make_persistent_id(("profile_quick", i)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter().rect_filled(
                    item_rect.shrink2(egui::vec2(2.0, 1.0)),
                    egui::CornerRadius::same(6),
                    pal.surface_soft,
                );
            }
            let color = if resp.hovered() { pal.blue } else { pal.icon };
            let ic = Rect::from_center_size(
                egui::pos2(item_rect.center().x, item_rect.top() + 17.0),
                egui::vec2(17.0, 17.0),
            );
            paint_icon(ui.painter(), ic, icon, color);
            let lc = if resp.hovered() {
                pal.blue
            } else {
                pal.text_sub
            };
            text_centered(
                ui.painter(),
                egui::pos2(item_rect.center().x, item_rect.top() + 35.0),
                label,
                font(10.5),
                lc,
            );
            if resp.clicked() {
                *action = ProfileAction::Toast(format!("{label}功能即将上线"));
            }
        }
        y = row_top + 48.0;
        p.hline(cx0..=cx1, y, egui::Stroke::new(1.0, pal.border_soft));
        y += 2.0;

        // ---- 会员专属陪伴 ----
        let comp = Rect::from_min_size(egui::pos2(cx0 + 2.0, y), egui::vec2(cx1 - cx0 - 4.0, 37.0));
        p.rect_filled(
            comp,
            egui::CornerRadius::same(8),
            if pal.dark {
                rgb(36, 44, 60)
            } else {
                rgb(0xf6, 0xf8, 0xff)
            },
        );
        let days = days_since(&user.created_at).unwrap_or(0);
        let cy = comp.center().y;
        let t1 = text_vcenter(
            &p,
            comp.left() + 8.0,
            cy,
            "会员专属陪伴",
            font(11.0),
            pal.text_sub,
        );
        let t2 = text_vcenter(
            &p,
            t1.right(),
            cy,
            &format!(" {days} "),
            bold_font(&self.theme, 11.0, pal.blue),
            pal.blue,
        );
        text_vcenter(&p, t2.right(), cy, "天", font(11.0), pal.text_sub);

        let more = "了解会员权益";
        let mw = measure(&p, more, font(10.5));
        let chev = egui::pos2(comp.right() - 10.0, cy);
        paint_chevron(&p, chev, 11.0, pal.text_muted);
        let more_rect = Rect::from_min_size(
            egui::pos2(chev.x - 4.0 - mw, cy - 9.0),
            egui::vec2(mw + 8.0, 18.0),
        );
        let resp = ui
            .interact(
                more_rect,
                ui.make_persistent_id("profile_vip_learn"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        text_vcenter(
            ui.painter(),
            more_rect.left(),
            cy,
            more,
            font(10.5),
            if resp.hovered() {
                pal.blue
            } else {
                pal.text_muted
            },
        );
        if resp.clicked() {
            *action = ProfileAction::Toast("会员权益说明即将上线".into());
        }
        y += 37.0 + 16.0;

        // ---- 我的云空间 ----
        let head = Rect::from_min_size(egui::pos2(cx0 + 2.0, y), egui::vec2(cx1 - cx0 - 4.0, 24.0));
        paint_icon(
            &p,
            Rect::from_min_size(
                egui::pos2(head.left() + 6.0, head.center().y - 8.0),
                egui::vec2(16.0, 16.0),
            ),
            "cloud",
            pal.icon,
        );
        text_vcenter(
            &p,
            head.left() + 6.0 + 16.0 + 5.0,
            head.center().y,
            "我的云空间",
            bold_font(&self.theme, 12.5, pal.text),
            pal.text,
        );
        let manage = "管理";
        let mgw = measure(&p, manage, font(11.0));
        let manage_rect = Rect::from_min_size(
            egui::pos2(head.right() - mgw - 4.0, head.center().y - 9.0),
            egui::vec2(mgw + 8.0, 18.0),
        );
        let resp = ui
            .interact(
                manage_rect,
                ui.make_persistent_id("profile_cloud_manage"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        text_vcenter(
            ui.painter(),
            manage_rect.left() + 4.0,
            head.center().y,
            manage,
            font(11.0),
            if resp.hovered() {
                pal.blue
            } else {
                pal.text_muted
            },
        );
        if resp.clicked() {
            *action = ProfileAction::Toast("云空间管理即将上线".into());
        }
        y += 24.0 + 11.0;

        let bar = Rect::from_min_size(egui::pos2(cx0 + 8.0, y), egui::vec2(cx1 - cx0 - 16.0, 5.0));
        p.rect_filled(
            bar,
            egui::CornerRadius::same(99),
            if pal.dark {
                rgb(52, 56, 64)
            } else {
                rgb(0xe9, 0xed, 0xf5)
            },
        );
        let fill = Rect::from_min_size(bar.min, egui::vec2(bar.width() * 0.24, bar.height()));
        paint_gradient(
            &p,
            fill,
            2.5,
            rgb(0x3b, 0x8b, 0xff),
            rgb(0x1d, 0x6d, 0xff),
            true,
        );
        y += 5.0 + 9.0;

        let usage_cy = y + 8.0;
        text_vcenter(
            &p,
            cx0 + 8.0,
            usage_cy,
            "589.74M / 1.0G",
            font(11.5),
            pal.text_sub,
        );
        let ew = measure(&p, "扩容", bold_font(&self.theme, 11.5, pal.blue));
        let expand_rect = Rect::from_min_size(
            egui::pos2(cx1 - 8.0 - ew - 4.0, usage_cy - 9.0),
            egui::vec2(ew + 8.0, 18.0),
        );
        let resp = ui
            .interact(
                expand_rect,
                ui.make_persistent_id("profile_cloud_expand"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        text_vcenter(
            ui.painter(),
            expand_rect.left() + 4.0,
            usage_cy,
            "扩容",
            bold_font(&self.theme, 11.5, pal.blue),
            pal.blue,
        );
        if resp.clicked() {
            *action = ProfileAction::Toast("云空间扩容即将上线".into());
        }
        y += 18.0 + 10.0;

        // ---- 菜单列表 ----
        p.hline(cx0..=cx1, y, egui::Stroke::new(1.0, pal.border_soft));
        y += 8.0;
        for (i, (icon, label, sub)) in MENU_ITEMS.iter().enumerate() {
            let item = Rect::from_min_size(egui::pos2(cx0, y), egui::vec2(cx1 - cx0, 42.0));
            let resp = ui
                .interact(
                    item,
                    ui.make_persistent_id(("profile_menu", i)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter()
                    .rect_filled(item, egui::CornerRadius::same(8), pal.surface_soft);
            }
            let cy = item.center().y;
            let painter = ui.painter();
            let ic = Rect::from_min_size(
                egui::pos2(item.left() + 7.0, cy - 8.0),
                egui::vec2(16.0, 16.0),
            );
            paint_icon(
                painter,
                ic,
                icon,
                if resp.hovered() { pal.blue } else { pal.icon },
            );
            text_vcenter(
                painter,
                item.left() + 7.0 + 16.0 + 10.0,
                cy,
                label,
                font(12.5),
                pal.text,
            );
            paint_chevron(
                painter,
                egui::pos2(item.right() - 9.0, cy),
                11.0,
                pal.arrow_dim,
            );
            let sw = measure(painter, sub, font(10.5));
            text_vcenter(
                painter,
                item.right() - 9.0 - 4.0 - sw,
                cy,
                sub,
                font(10.5),
                pal.text_muted,
            );
            if resp.clicked() {
                *action = ProfileAction::Toast(format!("{label}功能即将上线"));
            }
            y += 42.0;
        }

        card.bottom()
    }

    // ------------------------------------------------------------------------
    // 右侧：会员权益页
    // ------------------------------------------------------------------------
    fn profile_draw_benefits(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        origin: egui::Pos2,
        width: f32,
        action: &mut ProfileAction,
    ) -> f32 {
        let x0 = origin.x;
        let y0 = origin.y;
        let p = ui.painter().clone();
        let pad_l = 24.0;
        let pad_r = 24.0;
        let pad_t = 16.0;
        let pad_b = 26.0;
        let inner_x0 = x0 + pad_l;
        let inner_w = width - pad_l - pad_r;

        // 高度：16 + 页签 45 + 标题 31 + 会员卡 316 + 标题 43 + 服务两行 142 + 底 26
        let h = pad_t + 45.0 + 31.0 + VIP_CARD_H + 43.0 + 64.0 * 2.0 + 14.0 + pad_b;
        let card = Rect::from_min_size(egui::pos2(x0, y0), egui::vec2(width, h));
        paint_soft_shadow(
            &p,
            card,
            PANEL_RADIUS,
            rgba(0, 0, 0, if pal.dark { 0.30 } else { 0.025 }),
            2.0,
            8.0,
        );
        p.rect_filled(card, egui::CornerRadius::same(PANEL_RADIUS), pal.surface);
        p.rect_stroke(
            card,
            egui::CornerRadius::same(PANEL_RADIUS),
            egui::Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );

        let mut y = y0 + pad_t;

        // ---- 页签 ----
        let tabs_bottom = self.profile_draw_tabs(ui, pal, inner_x0, y, "benefits");
        y = tabs_bottom;

        // ---- 「会员权益」标题行 ----
        y += 22.0;
        text_vcenter(
            ui.painter(),
            inner_x0,
            y + 9.0,
            "会员权益",
            bold_font(&self.theme, 15.0, pal.text),
            pal.text,
        );
        let more = "查看更多权益";
        let mw = measure(&p, more, font(11.5));
        let chev = egui::pos2(inner_x0 + inner_w - 5.0, y + 9.0);
        paint_chevron(ui.painter(), chev, 11.0, pal.text_muted);
        let more_rect =
            Rect::from_min_size(egui::pos2(chev.x - 4.0 - mw, y), egui::vec2(mw + 8.0, 18.0));
        let resp = ui
            .interact(
                more_rect,
                ui.make_persistent_id("profile_more_benefits"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        text_vcenter(
            ui.painter(),
            more_rect.left(),
            y + 9.0,
            more,
            font(11.5),
            if resp.hovered() {
                pal.blue
            } else {
                pal.text_muted
            },
        );
        if resp.clicked() {
            *action = ProfileAction::Toast("更多权益说明即将上线".into());
        }
        y += 9.0 + 14.0;

        // ---- 两张会员卡 ----
        let gap = 16.0;
        let cw = (inner_w - gap) * 0.5;
        let super_rect = Rect::from_min_size(egui::pos2(inner_x0, y), egui::vec2(cw, VIP_CARD_H));
        let extra_rect = Rect::from_min_size(
            egui::pos2(inner_x0 + cw + gap, y),
            egui::vec2(cw, VIP_CARD_H),
        );
        self.profile_draw_vip_card(
            ui,
            pal,
            super_rect,
            false,
            "Markd 天使会员",
            "包含200+功能与内容权益",
            ANGEL_FEATURES,
            "会员已到期 | 立即续费",
            "angel",
            action,
        );
        self.profile_draw_vip_card(
            ui,
            pal,
            extra_rect,
            true,
            "Markd 终身会员",
            "尊享260+会员权益（含天使会员全部）",
            LIFETIME_FEATURES,
            "立即开通",
            "lifetime",
            action,
        );
        y += VIP_CARD_H;

        // ---- 「会员服务」标题行 ----
        y += 22.0;
        text_vcenter(
            ui.painter(),
            inner_x0,
            y + 9.0,
            "会员服务",
            bold_font(&self.theme, 15.0, pal.text),
            pal.text,
        );
        let all = "全部服务";
        let aw = measure(&p, all, font(11.5));
        let chev2 = egui::pos2(inner_x0 + inner_w - 5.0, y + 9.0);
        paint_chevron(&p, chev2, 11.0, pal.text_muted);
        let all_rect = Rect::from_min_size(
            egui::pos2(chev2.x - 4.0 - aw, y),
            egui::vec2(aw + 8.0, 18.0),
        );
        let resp = ui
            .interact(
                all_rect,
                ui.make_persistent_id("profile_all_services"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        text_vcenter(
            ui.painter(),
            all_rect.left(),
            y + 9.0,
            all,
            font(11.5),
            if resp.hovered() {
                pal.blue
            } else {
                pal.text_muted
            },
        );
        if resp.clicked() {
            *action = ProfileAction::Toast("全部服务即将上线".into());
        }
        y += 9.0 + 14.0;

        // ---- 会员服务 3 列卡片 ----
        let sgap = 12.0;
        let vgap = 14.0;
        let sw = (inner_w - sgap * 2.0) / 3.0;
        for (i, (icon, label)) in SERVICES.iter().enumerate() {
            let col = i % 3;
            let row = i / 3;
            let rect = Rect::from_min_size(
                egui::pos2(
                    inner_x0 + col as f32 * (sw + sgap),
                    y + row as f32 * (64.0 + vgap),
                ),
                egui::vec2(sw, 64.0),
            );
            let resp = ui
                .interact(
                    rect,
                    ui.make_persistent_id(("profile_service", *label)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hovered = resp.hovered();
            let rr = if hovered {
                rect.translate(egui::vec2(0.0, -1.0))
            } else {
                rect
            };
            if hovered {
                paint_soft_shadow(&p, rr, 10, rgba(0x2a, 0x79, 0xff, 0.08), 3.0, 12.0);
            }
            let painter = ui.painter();
            painter.rect_filled(rr, egui::CornerRadius::same(10), pal.surface);
            painter.rect_stroke(
                rr,
                egui::CornerRadius::same(10),
                egui::Stroke::new(
                    1.0,
                    if hovered {
                        if pal.dark {
                            rgb(80, 110, 170)
                        } else {
                            rgb(0xbf, 0xd5, 0xff)
                        }
                    } else {
                        pal.border
                    },
                ),
                egui::StrokeKind::Inside,
            );
            let icon_color = if hovered {
                pal.blue
            } else if pal.dark {
                pal.icon
            } else {
                rgb(0x5b, 0x62, 0x70)
            };
            paint_icon(
                painter,
                Rect::from_min_size(
                    egui::pos2(rr.left() + 16.0, rr.center().y - 9.5),
                    egui::vec2(19.0, 19.0),
                ),
                icon,
                icon_color,
            );
            text_vcenter(
                painter,
                rr.left() + 16.0 + 19.0 + 12.0,
                rr.center().y,
                label,
                bold_font(&self.theme, 13.0, pal.text),
                pal.text,
            );
            paint_chevron(
                painter,
                egui::pos2(rr.right() - 16.0, rr.center().y),
                13.0,
                pal.arrow_dim,
            );
            if resp.clicked() {
                *action = ProfileAction::Toast(format!("{label}功能即将上线"));
            }
        }

        card.bottom()
    }

    /// 右侧主卡片的「会员权益 / 账号与设备」页签行，返回底线 y。
    fn profile_draw_tabs(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        x0: f32,
        y: f32,
        key: &str,
    ) -> f32 {
        let tab_h = 45.0;
        let p = ui.painter().clone();
        let tabs: [(&str, ProfileTab); 2] = [
            ("会员权益", ProfileTab::Benefits),
            ("账号与设备", ProfileTab::Devices),
        ];
        let mut tx = x0;
        let bottom = y + tab_h;
        for (label, target) in tabs {
            let tw = measure(&p, label, font(14.0)) + 4.0;
            let rect = Rect::from_min_size(egui::pos2(tx, y), egui::vec2(tw, tab_h));
            let resp = ui
                .interact(
                    rect,
                    ui.make_persistent_id((
                        "profile_tab",
                        key,
                        matches!(target, ProfileTab::Devices),
                    )),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let active = self.profile.tab == target;
            let color = if active {
                pal.blue
            } else if resp.hovered() {
                pal.text
            } else {
                pal.text_muted
            };
            let painter = ui.painter();
            text_centered(
                painter,
                egui::pos2(rect.center().x, y + 17.0),
                label,
                bold_font(&self.theme, 14.0, color),
                color,
            );
            if active {
                let bar = Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0, bottom - 2.5),
                    egui::vec2(tw - 4.0, 2.5),
                );
                painter.rect_filled(bar, egui::CornerRadius::same(2), pal.blue);
            }
            if resp.clicked() && !active {
                self.profile.tab = target;
                if target == ProfileTab::Devices {
                    // 进入设备页后由 profile_poll 自动发请求；若之前失败过则重置重试。
                    if matches!(self.profile.sessions, SessionsState::Error(_)) {
                        self.profile.sessions = SessionsState::Idle;
                    }
                }
            }
            tx += tw + 30.0;
        }
        p.hline(
            x0..=(x0 + 10_000.0),
            bottom,
            egui::Stroke::new(1.0, pal.border_soft),
        );
        bottom
    }

    #[allow(clippy::too_many_arguments)]
    fn profile_draw_vip_card(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        rect: Rect,
        lifetime: bool,
        title: &str,
        desc: &str,
        features: &[(&str, &str)],
        btn_label: &str,
        key: &str,
        action: &mut ProfileAction,
    ) {
        let p = ui.painter().clone();
        let (bg1, bg2, border, tick, btn_txt, btn1, btn2, btn_hover, btn_hover2) = if lifetime {
            if pal.dark {
                (
                    rgb(52, 36, 46),
                    rgb(44, 32, 42),
                    rgb(96, 64, 82),
                    rgb(0xf0, 0x7a, 0xa8),
                    rgb(0xff, 0xb8, 0xd6),
                    rgb(0x7e, 0x4b, 0x86),
                    rgb(0x5a, 0x3a, 0x86),
                    rgb(0x9a, 0x62, 0xa4),
                    rgb(0x6c, 0x48, 0x9e),
                )
            } else {
                (
                    rgb(0xfd, 0xf1, 0xf5),
                    rgb(0xf7, 0xe8, 0xef),
                    rgb(0xf3, 0xdb, 0xe4),
                    rgb(0xd9, 0x4f, 0x79),
                    rgb(0xb9, 0x32, 0x5d),
                    rgb(0xf3, 0xd8, 0xe2),
                    rgb(0xe8, 0xc2, 0xd1),
                    rgb(0xf7, 0xe3, 0xea),
                    rgb(0xee, 0xcc, 0xda),
                )
            }
        } else if pal.dark {
            (
                rgb(52, 46, 36),
                rgb(44, 40, 32),
                rgb(96, 80, 56),
                rgb(0xe8, 0xb0, 0x58),
                rgb(0xf2, 0xc4, 0x7a),
                rgb(0x84, 0x68, 0x40),
                rgb(0x5e, 0x4a, 0x2e),
                rgb(0x9a, 0x7c, 0x4e),
                rgb(0x6e, 0x58, 0x36),
            )
        } else {
            (
                rgb(0xfd, 0xf5, 0xe6),
                rgb(0xf8, 0xec, 0xd5),
                rgb(0xf0, 0xe2, 0xc8),
                rgb(0xd6, 0x92, 0x2c),
                rgb(0x93, 0x62, 0x1a),
                rgb(0xf3, 0xdf, 0xb9),
                rgb(0xe8, 0xca, 0x93),
                rgb(0xf8, 0xe8, 0xcc),
                rgb(0xef, 0xd6, 0xa8),
            )
        };
        paint_gradient(&p, rect, 12.0, bg1, bg2, false);
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let left = rect.left() + 20.0;
        let right = rect.right() - 20.0;
        let mut y = rect.top() + 18.0;

        // 头部：徽章 + 名称 + 说明
        let badge = Rect::from_min_size(egui::pos2(left, y), egui::vec2(28.0, 30.0));
        paint_badge(&p, badge, lifetime);
        text_at(
            &p,
            egui::pos2(badge.right() + 10.0, y + 1.0),
            title,
            bold_font(&self.theme, 14.5, pal.text),
            pal.text,
        );
        text_at(
            &p,
            egui::pos2(badge.right() + 10.0, y + 20.0),
            desc,
            font(10.5),
            pal.text_sub,
        );
        y += 30.0 + 18.0;

        // 权益列表
        let f_benefit = font(11.5);
        let f_value = font(11.0);
        let line_h = 21.0;
        for (name, value) in features {
            let c = egui::pos2(left + 6.5, y + 9.0);
            p.circle_filled(c, 6.5, tick);
            let tick_pts = vec![
                egui::pos2(c.x - 3.0, c.y),
                egui::pos2(c.x - 0.8, c.y + 2.2),
                egui::pos2(c.x + 3.2, c.y - 2.4),
            ];
            p.add(egui::Shape::line(
                tick_pts,
                egui::Stroke::new(1.6, Color32::WHITE),
            ));
            text_vcenter(
                &p,
                left + 13.0 + 7.0,
                y + 9.0,
                name,
                f_benefit.clone(),
                if pal.dark {
                    pal.text_sub
                } else {
                    rgb(0x3f, 0x45, 0x4f)
                },
            );
            let vw = measure(&p, value, f_value.clone());
            text_vcenter(
                &p,
                right - vw,
                y + 9.0,
                value,
                f_value.clone(),
                pal.text_sub,
            );
            y += line_h;
        }

        // 操作按钮（底部留 16 内边距 + 「了解更多」链接 16 高 + 12 间距 + 按钮 36 高）
        let btn_y = rect.bottom() - 16.0 - 16.0 - 12.0 - 36.0;
        let btn = Rect::from_min_size(egui::pos2(left, btn_y), egui::vec2(right - left, 36.0));
        let resp = ui
            .interact(
                btn,
                ui.make_persistent_id(("profile_vip_btn", key)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let (c1, c2) = if resp.hovered() {
            (btn_hover, btn_hover2)
        } else {
            (btn1, btn2)
        };
        paint_gradient(ui.painter(), btn, 8.0, c1, c2, true);
        text_centered(
            ui.painter(),
            btn.center(),
            btn_label,
            bold_font(&self.theme, 12.0, btn_txt),
            btn_txt,
        );
        if resp.clicked() {
            *action = ProfileAction::Toast(format!("{title}开通功能即将上线"));
        }

        // 底部「了解更多会员权益」链接
        let more = "了解更多会员权益";
        let mw = measure(&p, more, font(11.0));
        let cy = rect.bottom() - 16.0 - 8.0;
        let mid = (left + right) * 0.5;
        let text_x = mid - (mw + 14.0) * 0.5;
        let chev = egui::pos2(text_x + mw + 9.0, cy);
        paint_chevron(&p, chev, 11.0, pal.text_muted);
        text_vcenter(&p, text_x, cy, more, font(11.0), pal.text_muted);
    }

    // ------------------------------------------------------------------------
    // 右侧：账号与设备页
    // ------------------------------------------------------------------------
    #[allow(clippy::too_many_arguments)]
    fn profile_draw_devices(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        origin: egui::Pos2,
        width: f32,
        user: &markd_auth::UserDto,
        sessions: &SessionsState,
        revoking: Option<i64>,
        action: &mut ProfileAction,
    ) -> f32 {
        let x0 = origin.x;
        let y0 = origin.y;
        let p = ui.painter().clone();
        let pad_l = 24.0;
        let pad_r = 24.0;
        let pad_t = 16.0;
        let pad_b = 26.0;
        let inner_x0 = x0 + pad_l;
        let inner_w = width - pad_l - pad_r;

        let device_count = match sessions {
            SessionsState::Loaded(list) => list.len(),
            _ => 0,
        };
        let session_rows = match sessions {
            SessionsState::Loaded(list) => list.len().max(1),
            _ => 1,
        };
        // 高度：16 + 页签 45 + 22 + 横幅 132 + 12 + 安全 3 行 198 + 设备区（标题 26 + 行 + 12）+ 底 26
        let h = pad_t
            + 45.0
            + 22.0
            + 132.0
            + 12.0
            + 66.0 * 3.0
            + 12.0
            + 26.0
            + session_rows as f32 * 66.0
            + pad_b;
        let card = Rect::from_min_size(egui::pos2(x0, y0), egui::vec2(width, h));
        paint_soft_shadow(
            &p,
            card,
            PANEL_RADIUS,
            rgba(0, 0, 0, if pal.dark { 0.30 } else { 0.025 }),
            2.0,
            8.0,
        );
        p.rect_filled(card, egui::CornerRadius::same(PANEL_RADIUS), pal.surface);
        p.rect_stroke(
            card,
            egui::CornerRadius::same(PANEL_RADIUS),
            egui::Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );

        let mut y = y0 + pad_t;

        // ---- 页签 ----
        let tabs_bottom = self.profile_draw_tabs(ui, pal, inner_x0, y, "devices");
        y = tabs_bottom + 22.0;

        // ---- 安全评分横幅 ----
        let banner = Rect::from_min_size(egui::pos2(inner_x0, y), egui::vec2(inner_w, 132.0));
        if pal.dark {
            paint_gradient(&p, banner, 12.0, rgb(30, 44, 72), rgb(32, 38, 52), false);
        } else {
            paint_hgradient3(
                &p,
                banner,
                12.0,
                [
                    (0.0, rgb(0xea, 0xf2, 0xff)),
                    (0.58, rgb(0xf5, 0xf8, 0xff)),
                    (1.0, rgb(0xef, 0xf4, 0xfd)),
                ],
            );
        }
        p.rect_stroke(
            banner,
            egui::CornerRadius::same(12),
            egui::Stroke::new(
                1.0,
                if pal.dark {
                    rgb(52, 66, 96)
                } else {
                    rgb(0xdb, 0xe7, 0xfb)
                },
            ),
            egui::StrokeKind::Inside,
        );

        // 安全评分：按已完成的账号安全项推导（密码 40 + 手机 20 + 邮箱 20 + 二步验证 20）
        let has_phone = user
            .phone
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        let has_email = user
            .email
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        let mut score: i32 = 40;
        if has_phone {
            score += 20;
        }
        if has_email {
            score += 20;
        }
        score += 20; // 二步验证：当前为占位态「已开启」
        let score = score.min(100);

        let bx = banner.left() + 26.0;
        let mut by = banner.top() + 20.0;
        let t1 = "账号安全评分：";
        let w1 = measure(&p, t1, bold_font(&self.theme, 15.0, pal.text));
        text_vcenter(
            &p,
            bx,
            by + 10.0,
            t1,
            bold_font(&self.theme, 15.0, pal.text),
            pal.text,
        );
        text_vcenter(
            &p,
            bx + w1 + 2.0,
            by + 10.0,
            &score.to_string(),
            bold_font(&self.theme, 20.0, pal.ok_green),
            pal.ok_green,
        );
        by += 30.0;

        let t2 = "在线设备：";
        let w2 = measure(&p, t2, font(14.0));
        text_vcenter(&p, bx, by + 9.0, t2, font(14.0), pal.text);
        let count_str = format!("{device_count} 台");
        let wc = measure(&p, &count_str, bold_font(&self.theme, 14.0, pal.blue));
        text_vcenter(
            &p,
            bx + w2 + 2.0,
            by + 9.0,
            &count_str,
            bold_font(&self.theme, 14.0, pal.blue),
            pal.blue,
        );

        // 「下线其他设备」：逐台调用吊销接口（先下线排在最前的其他设备）
        let others: Vec<i64> = match sessions {
            SessionsState::Loaded(list) => {
                list.iter().filter(|s| !s.current).map(|s| s.id).collect()
            }
            _ => Vec::new(),
        };
        let link = "下线其他设备";
        let lw = measure(&p, link, font(11.5));
        let link_x = bx + w2 + 2.0 + wc + 16.0;
        let link_rect = Rect::from_min_size(
            egui::pos2(link_x - 2.0, by + 9.0 - 10.0),
            egui::vec2(lw + 20.0, 20.0),
        );
        let link_resp = ui
            .interact(
                link_rect,
                ui.make_persistent_id("profile_revoke_others"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if others.is_empty() {
                "暂无其他在线设备".to_string()
            } else {
                format!("下线其他 {} 台设备", others.len())
            });
        let lc = if link_resp.hovered() && !others.is_empty() {
            pal.blue
        } else {
            pal.text_muted
        };
        paint_chevron(&p, egui::pos2(link_x + lw + 8.0, by + 9.0), 11.0, lc);
        text_vcenter(&p, link_x, by + 9.0, link, font(11.5), lc);
        if link_resp.clicked() {
            if let Some(&first) = others.first() {
                *action = ProfileAction::Revoke(first);
            } else {
                *action = ProfileAction::Toast("暂无其他在线设备".into());
            }
        }
        by += 26.0;

        text_vcenter(
            &p,
            bx,
            by + 8.0,
            "定期检查账号安全设置，保障账号与数据安全",
            font(11.0),
            pal.text_muted,
        );

        // 右侧盾牌插画
        let shield_rect = Rect::from_min_size(
            egui::pos2(banner.right() - 26.0 - 130.0, banner.top() + 8.0),
            egui::vec2(130.0, 120.0),
        );
        paint_shield(&p, shield_rect);

        y = banner.bottom() + 12.0;

        // ---- 安全设置 3 行 ----
        let phone_op = if has_phone {
            "更换手机"
        } else {
            "去绑定"
        };
        let phone_desc = if has_phone { "已绑定" } else { "未绑定" };
        let rows: [(&str, &str, &str, &str, bool); 3] = [
            ("绑定手机", phone_desc, phone_op, "phone", has_phone),
            ("绑定微信", "暂未绑定", "去绑定", "wechat", false),
            (
                "开启二步验证",
                "在新设备登录时需二次确认",
                "已开启",
                "twofa",
                true,
            ),
        ];
        for (name, desc, op, key, done) in rows {
            let row = Rect::from_min_size(egui::pos2(inner_x0, y), egui::vec2(inner_w, 66.0));
            let resp = ui
                .interact(
                    row,
                    ui.make_persistent_id(("profile_sec", key)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter()
                    .rect_filled(row, egui::CornerRadius::same(8), pal.surface_soft);
            }
            ui.painter().hline(
                row.x_range(),
                row.bottom() - 0.5,
                egui::Stroke::new(1.0, pal.border_soft),
            );
            let cy = row.center().y;
            let nx = inner_x0 + 6.0;
            let nw = measure(&p, name, bold_font(&self.theme, 13.0, pal.text));
            let painter = ui.painter();
            text_vcenter(
                painter,
                nx,
                cy,
                name,
                bold_font(&self.theme, 13.0, pal.text),
                pal.text,
            );
            if done {
                paint_icon(
                    painter,
                    Rect::from_center_size(egui::pos2(nx + nw + 14.0, cy), egui::vec2(17.0, 17.0)),
                    "check_circle",
                    pal.ok_green,
                );
            }
            text_vcenter(painter, nx + 180.0, cy, desc, font(11.5), pal.text_muted);
            let ow = measure(painter, op, font(11.5));
            let ox = inner_x0 + inner_w - 6.0 - ow - 16.0;
            let op_color = if resp.hovered() {
                pal.blue
            } else if pal.dark {
                pal.blue
            } else {
                pal.blue
            };
            text_vcenter(painter, ox, cy, op, font(11.5), op_color);
            paint_chevron(
                painter,
                egui::pos2(inner_x0 + inner_w - 11.0, cy),
                11.0,
                pal.arrow_dim,
            );
            if resp.clicked() {
                *action = ProfileAction::Toast(format!("{name}功能即将上线"));
            }
            y += 66.0;
        }
        y += 12.0;

        // ---- 真实登录设备列表 ----
        let header_y = y;
        text_vcenter(
            ui.painter(),
            inner_x0,
            header_y + 10.0,
            "登录设备",
            bold_font(&self.theme, 14.0, pal.text),
            pal.text,
        );
        let refresh_rect = Rect::from_min_size(
            egui::pos2(inner_x0 + inner_w - 62.0, header_y),
            egui::vec2(62.0, 22.0),
        );
        let refresh_resp = ui
            .interact(
                refresh_rect,
                ui.make_persistent_id("profile_refresh_sessions"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("重新拉取登录设备列表");
        let rc = if refresh_resp.hovered() {
            pal.blue
        } else {
            pal.text_sub
        };
        let painter = ui.painter();
        paint_icon(
            painter,
            Rect::from_min_size(
                egui::pos2(refresh_rect.right() - 14.0, header_y + 4.5),
                egui::vec2(13.0, 13.0),
            ),
            "fresh",
            rc,
        );
        text_vcenter(
            painter,
            refresh_rect.left() + 2.0,
            header_y + 11.0,
            "刷新",
            font(11.5),
            rc,
        );
        if refresh_resp.clicked() {
            *action = ProfileAction::RefreshSessions;
        }
        y += 26.0;

        match sessions {
            SessionsState::Idle | SessionsState::Loading => {
                let row = Rect::from_min_size(egui::pos2(inner_x0, y), egui::vec2(inner_w, 56.0));
                ui.painter()
                    .rect_filled(row, egui::CornerRadius::same(10), pal.surface_soft);
                text_centered(
                    ui.painter(),
                    row.center(),
                    "正在加载登录设备…",
                    font(12.0),
                    pal.text_muted,
                );
            }
            SessionsState::Error(msg) => {
                let row = Rect::from_min_size(egui::pos2(inner_x0, y), egui::vec2(inner_w, 56.0));
                ui.painter()
                    .rect_filled(row, egui::CornerRadius::same(10), pal.surface_soft);
                text_centered(
                    ui.painter(),
                    egui::pos2(row.center().x, row.center().y - 8.0),
                    &format!("加载登录设备失败：{msg}"),
                    font(12.0),
                    pal.text_sub,
                );
                text_centered(
                    ui.painter(),
                    egui::pos2(row.center().x, row.center().y + 10.0),
                    "点右上角「刷新」重试",
                    font(11.0),
                    pal.text_muted,
                );
            }
            SessionsState::Loaded(list) if list.is_empty() => {
                let row = Rect::from_min_size(egui::pos2(inner_x0, y), egui::vec2(inner_w, 56.0));
                ui.painter()
                    .rect_filled(row, egui::CornerRadius::same(10), pal.surface_soft);
                text_centered(
                    ui.painter(),
                    row.center(),
                    "暂无登录设备记录",
                    font(12.0),
                    pal.text_muted,
                );
            }
            SessionsState::Loaded(list) => {
                for s in list {
                    let row =
                        Rect::from_min_size(egui::pos2(inner_x0, y), egui::vec2(inner_w, 58.0));
                    let is_revoking = revoking == Some(s.id);
                    let painter = ui.painter();
                    painter.rect_filled(row, egui::CornerRadius::same(10), pal.surface_soft);
                    painter.rect_stroke(
                        row,
                        egui::CornerRadius::same(10),
                        egui::Stroke::new(1.0, pal.border_soft),
                        egui::StrokeKind::Inside,
                    );
                    paint_icon(
                        painter,
                        Rect::from_min_size(
                            egui::pos2(row.left() + 14.0, row.center().y - 10.0),
                            egui::vec2(20.0, 20.0),
                        ),
                        "switch",
                        pal.icon,
                    );
                    let device = s
                        .device_name
                        .clone()
                        .filter(|d| !d.trim().is_empty())
                        .unwrap_or_else(|| "未知设备".to_string());
                    let mut tx = row.left() + 14.0 + 20.0 + 12.0;
                    let title_rect = text_vcenter(
                        painter,
                        tx,
                        row.center().y - 10.0,
                        &device,
                        bold_font(&self.theme, 12.5, pal.text),
                        pal.text,
                    );
                    tx = title_rect.right() + 8.0;
                    if s.current {
                        let tag = Rect::from_min_size(
                            egui::pos2(tx, row.center().y - 18.0),
                            egui::vec2(36.0, 16.0),
                        );
                        painter.rect_filled(tag, egui::CornerRadius::same(4), pal.blue_soft);
                        text_centered(painter, tag.center(), "当前", font(10.0), pal.blue);
                        tx = tag.right() + 8.0;
                    }
                    if let Some(plat) = s.platform.clone().filter(|p| !p.trim().is_empty()) {
                        let tag_w = measure(painter, &plat, font(10.0)) + 12.0;
                        let tag = Rect::from_min_size(
                            egui::pos2(tx, row.center().y - 18.0),
                            egui::vec2(tag_w, 16.0),
                        );
                        painter.rect_stroke(
                            tag,
                            egui::CornerRadius::same(4),
                            egui::Stroke::new(1.0, pal.border),
                            egui::StrokeKind::Inside,
                        );
                        text_centered(painter, tag.center(), &plat, font(10.0), pal.text_sub);
                    }
                    // 副行：IP · 最近活跃
                    let mut parts: Vec<String> = Vec::new();
                    if let Some(ip) = s.ip_address.as_deref().filter(|s| !s.is_empty()) {
                        parts.push(format!("IP {ip}"));
                    }
                    if let Some(t) = s.last_used_at.as_deref().filter(|s| !s.is_empty()) {
                        parts.push(format!("最近活跃 {}", fmt_local_time(t)));
                    } else if !s.created_at.is_empty() {
                        parts.push(format!("登录于 {}", fmt_local_time(&s.created_at)));
                    }
                    let line2 = parts.join("  ·  ");
                    text_vcenter(
                        painter,
                        row.left() + 14.0 + 20.0 + 12.0,
                        row.center().y + 11.0,
                        &line2,
                        font(10.8),
                        pal.text_muted,
                    );

                    // 右侧操作：当前会话不可下线；其余会话提供「下线」
                    if !s.current {
                        let op_label = if is_revoking {
                            "下线中…"
                        } else {
                            "下线"
                        };
                        let ow = measure(painter, op_label, font(11.5)) + 18.0;
                        let op_rect = Rect::from_min_size(
                            egui::pos2(row.right() - 14.0 - ow, row.center().y - 12.0),
                            egui::vec2(ow, 24.0),
                        );
                        let busy = is_revoking || revoking.is_some();
                        let resp = ui
                            .interact(
                                op_rect,
                                ui.make_persistent_id(("profile_session_offline", s.id)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(if busy {
                                egui::CursorIcon::Default
                            } else {
                                egui::CursorIcon::PointingHand
                            })
                            .on_hover_text("吊销该设备的登录会话");
                        let color = if busy {
                            pal.text_muted
                        } else if resp.hovered() {
                            rgb(0xe0, 0x4b, 0x4b)
                        } else {
                            pal.blue
                        };
                        paint_chevron(
                            painter,
                            egui::pos2(op_rect.right() - 6.0, row.center().y),
                            10.0,
                            color,
                        );
                        text_vcenter(
                            painter,
                            op_rect.left(),
                            row.center().y,
                            op_label,
                            font(11.5),
                            color,
                        );
                        if resp.clicked() && !busy {
                            *action = ProfileAction::Revoke(s.id);
                        }
                    } else {
                        let on = "本机在线";
                        let w = measure(painter, on, font(11.0));
                        text_vcenter(
                            painter,
                            row.right() - 14.0 - w,
                            row.center().y,
                            on,
                            font(11.0),
                            pal.text_muted,
                        );
                    }
                    y += 58.0 + 8.0;
                }
            }
        }

        card.bottom()
    }
}
