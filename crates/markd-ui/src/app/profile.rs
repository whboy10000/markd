//! 「个人中心」页：登录后点首页账号胶囊或标题栏头像 / VIP 标新开的标签页。
//!
//! 版式：顶部 50px 操作栏（切换账号 / 退出账号）+ 下方 264px 左栏（账号信息、
//! 真实会员状态卡、快捷导航）与右侧主区（会员权益 / 我的订单 / 会员流水 / 账号与设备）。
//! 所有内容均来自真实后端（`/api/v1/me/membership*`、`/api/v1/membership/*`、
//! `/api/v1/auth/sessions`）；套餐、订单、兑换与会员门控逻辑见 `app/membership.rs`。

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

// ============================================================================
// 状态
// ============================================================================

/// 个人中心右侧主区页签。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum ProfileTab {
    /// 会员权益：当前状态 + 套餐选择 + 权益对比。
    #[default]
    Benefits,
    /// 我的订单。
    Orders,
    /// 会员权益变更流水。
    Logs,
    /// 账号与设备：登录设备管理。
    Devices,
}

impl ProfileTab {
    const ALL: [ProfileTab; 4] = [
        ProfileTab::Benefits,
        ProfileTab::Orders,
        ProfileTab::Logs,
        ProfileTab::Devices,
    ];

    fn label(self) -> &'static str {
        match self {
            ProfileTab::Benefits => "会员权益",
            ProfileTab::Orders => "我的订单",
            ProfileTab::Logs => "会员流水",
            ProfileTab::Devices => "账号与设备",
        }
    }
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
    /// 会员权益页当前选中的套餐 code（`None` 时按当前会员方案 / 推荐套餐自动选中）。
    pub(super) selected_plan: Option<String>,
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
            selected_plan: None,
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
            self.selected_plan = None;
            self.pending = None;
            self.revoking = None;
        }
    }
}

/// 页面底色（CentralPanel 填充）：浅色 `#f4f5f7`、深色取暗色背景。
pub(super) fn profile_page_color(theme: &Theme) -> Color32 {
    ProfilePalette::new(theme).bg
}

/// 配对色：浅色严格取参考稿色值，深色对应主题深色阶。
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

    fn danger(&self) -> Color32 {
        if self.dark {
            rgb(236, 100, 100)
        } else {
            rgb(0xd9, 0x3d, 0x3d)
        }
    }

    fn gold(&self) -> Color32 {
        if self.dark {
            rgb(232, 176, 88)
        } else {
            rgb(0xc8, 0x86, 0x1e)
        }
    }

    fn gold_soft(&self) -> Color32 {
        if self.dark {
            rgb(64, 52, 32)
        } else {
            rgb(0xfd, 0xf2, 0xdd)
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

/// 多边形渐变填充（盾牌插画）：顶点沿对角线方向取色，扇形三角化。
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
}

/// 24 网格矢量图标。
fn paint_icon(painter: &egui::Painter, rect: Rect, name: &str, color: Color32) {
    let pen = Pen::new(painter, rect);
    match name {
        "copy" => {
            pen.rect(9.0, 9.0, 11.0, 11.0, 2.0, 1.8, color);
            pen.line(
                &[
                    (5.0, 15.0),
                    (4.0, 14.0),
                    (4.0, 6.0),
                    (6.0, 4.0),
                    (14.0, 4.0),
                    (15.0, 5.0),
                ],
                color,
                1.8,
            );
        }
        "file_text" => {
            pen.rect(5.0, 3.0, 14.0, 18.0, 2.0, 1.8, color);
            pen.line(&[(8.5, 8.0), (15.5, 8.0)], color, 1.6);
            pen.line(&[(8.5, 12.0), (15.5, 12.0)], color, 1.6);
            pen.line(&[(8.5, 16.0), (13.0, 16.0)], color, 1.6);
        }
        "dollar" => {
            pen.circle(12.0, 12.0, 9.0, 1.8, color);
            pen.line(&[(12.0, 7.0), (12.0, 17.0)], color, 1.8);
            pen.line(
                &[
                    (14.5, 9.5),
                    (12.0, 8.0),
                    (9.5, 9.5),
                    (9.5, 11.5),
                    (12.0, 12.0),
                    (14.5, 12.5),
                    (14.5, 14.5),
                    (12.0, 16.0),
                    (9.5, 14.5),
                ],
                color,
                1.6,
            );
        }
        "card" => {
            pen.rect(3.0, 5.0, 18.0, 14.0, 2.0, 1.8, color);
            pen.line(&[(3.0, 9.5), (21.0, 9.5)], color, 1.6);
            pen.line(&[(6.5, 14.5), (11.0, 14.5)], color, 1.6);
        }
        "star" => {
            pen.line(
                &[
                    (12.0, 3.5),
                    (14.6, 9.0),
                    (20.5, 9.8),
                    (16.2, 14.0),
                    (17.3, 20.0),
                    (12.0, 17.0),
                    (6.7, 20.0),
                    (7.8, 14.0),
                    (3.5, 9.8),
                    (9.4, 9.0),
                    (12.0, 3.5),
                ],
                color,
                1.7,
            );
        }
        "shield" => {
            pen.line(
                &[
                    (12.0, 3.0),
                    (19.0, 5.6),
                    (19.0, 11.5),
                    (12.0, 20.5),
                    (5.0, 11.5),
                    (5.0, 5.6),
                    (12.0, 3.0),
                ],
                color,
                1.8,
            );
            pen.line(&[(9.0, 11.5), (11.3, 13.8), (15.2, 9.4)], color, 1.8);
        }
        "ticket" => {
            pen.rect(3.0, 6.0, 18.0, 12.0, 2.0, 1.8, color);
            pen.line(&[(9.0, 6.5), (9.0, 8.0)], color, 1.6);
            pen.line(&[(9.0, 11.0), (9.0, 13.0)], color, 1.6);
            pen.line(&[(9.0, 16.0), (9.0, 17.5)], color, 1.6);
        }
        "switch" => {
            pen.line(&[(4.0, 8.0), (18.0, 8.0)], color, 1.8);
            pen.line(&[(15.0, 5.0), (18.0, 8.0), (15.0, 11.0)], color, 1.8);
            pen.line(&[(20.0, 16.0), (6.0, 16.0)], color, 1.8);
            pen.line(&[(9.0, 13.0), (6.0, 16.0), (9.0, 19.0)], color, 1.8);
        }
        "logout" => {
            pen.line(
                &[(10.0, 4.0), (6.0, 4.0), (6.0, 20.0), (10.0, 20.0)],
                color,
                1.8,
            );
            pen.line(&[(20.0, 12.0), (10.5, 12.0)], color, 1.8);
            pen.line(&[(15.0, 7.5), (20.0, 12.0), (15.0, 16.5)], color, 1.8);
        }
        "refresh" => {
            pen.line(
                &[
                    (19.0, 12.0),
                    (19.0, 8.0),
                    (16.0, 5.5),
                    (12.0, 5.0),
                    (8.0, 6.5),
                    (5.5, 10.0),
                ],
                color,
                1.7,
            );
            pen.line(
                &[
                    (5.0, 12.0),
                    (5.0, 16.0),
                    (8.0, 18.5),
                    (12.0, 19.0),
                    (16.0, 17.5),
                    (18.5, 14.0),
                ],
                color,
                1.7,
            );
            pen.line(&[(19.0, 4.5), (19.0, 8.0), (15.5, 8.0)], color, 1.7);
            pen.line(&[(5.0, 19.5), (5.0, 16.0), (8.5, 16.0)], color, 1.7);
        }
        "device" => {
            pen.rect(4.0, 5.0, 16.0, 11.0, 1.6, 1.7, color);
            pen.line(&[(2.5, 19.0), (21.5, 19.0)], color, 1.7);
            pen.line(&[(9.0, 16.0), (9.0, 19.0)], color, 1.7);
            pen.line(&[(15.0, 16.0), (15.0, 19.0)], color, 1.7);
        }
        "clock" => {
            pen.circle(12.0, 12.0, 8.5, 1.8, color);
            pen.line(&[(12.0, 7.5), (12.0, 12.0), (15.5, 14.0)], color, 1.7);
        }
        "check" => {
            pen.line(&[(5.0, 12.5), (10.0, 17.5), (19.5, 7.0)], color, 2.0);
        }
        _ => {
            pen.circle(12.0, 12.0, 8.0, 1.6, color);
        }
    }
}

fn paint_chevron(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let h = size * 0.5;
    painter.add(egui::Shape::line(
        vec![
            egui::pos2(center.x - h * 0.5, center.y - h),
            egui::pos2(center.x + h * 0.5, center.y),
            egui::pos2(center.x - h * 0.5, center.y + h),
        ],
        egui::Stroke::new(1.6, color),
    ));
}

fn font(size: f32) -> egui::FontId {
    egui::FontId::proportional(size)
}

fn measure(painter: &egui::Painter, text: &str, font: egui::FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

fn bold_font(theme: &Theme, size: f32, color: Color32) -> egui::FontId {
    theme.bold_fmt(size, color).font_id
}

/// 账号头像（圆）：外环 + 蓝色渐变内圆 + 首字。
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
    let size = (inner * 0.86).clamp(12.0, 26.0);
    painter.text(
        c,
        egui::Align2::CENTER_CENTER,
        initial,
        bold_font(theme, size, Color32::WHITE),
        Color32::WHITE,
    );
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

    let back = shield_pts(10.0, 6.0);
    painter.add(egui::Shape::convex_polygon(
        back,
        rgba(0x36, 0x63, 0xc8, 0.55),
        egui::Stroke::NONE,
    ));

    let front = shield_pts(0.0, 0.0);
    paint_poly_gradient(
        painter,
        &front,
        rgb(0x74, 0xac, 0xff),
        rgb(0x23, 0x53, 0xc8),
        None,
    );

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

    let check: Vec<Pos2> = [(49.0, 50.0), (60.0, 61.5), (83.0, 37.0)]
        .iter()
        .map(|&(x, y)| at(x, y))
        .collect();
    painter.add(egui::Shape::line(
        check,
        egui::Stroke::new(5.6 * sx, Color32::WHITE),
    ));

    painter.circle_filled(at(26.0, 22.0), 2.4 * sx, rgba(0xa9, 0xc6, 255, 0.9));
    painter.circle_filled(at(112.0, 88.0), 1.8 * sx, rgba(0x9c, 0xbc, 0xff, 0.75));
}

/// 格式化 RFC3339 时间为本地 `YYYY-MM-DD HH:MM`。
pub(super) fn fmt_local_time(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| s.to_string())
}

/// 格式化 RFC3339 时间为本地 `YYYY-MM-DD`。
fn fmt_local_date(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_else(|_| s.to_string())
}

// ============================================================================
// 页面骨架
// ============================================================================

/// 页内动作：绘制完成后统一处理（避免持借用期间改状态）。
enum ProfileAction {
    None,
    CopyId(String),
    SwitchAccount,
    Logout,
    RefreshSessions,
    Revoke(i64),
    SetTab(ProfileTab),
    RefreshPlans,
    RefreshSnapshot,
    RefreshOrders,
    RefreshLogs,
    SelectPlan(String),
    Checkout(String),
    PayOrder(markd_auth::OrderDto),
    CancelOrder(String),
    Redeem,
}

fn sidebar_card(pal: &ProfilePalette) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(egui::Stroke::new(1.0, pal.border))
        .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
        .inner_margin(egui::Margin::same(16))
}

fn soft_box(pal: &ProfilePalette) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.surface_soft)
        .stroke(egui::Stroke::new(1.0, pal.border_soft))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 10))
}

fn chip(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.label(egui::RichText::new(text).size(10.5).strong().color(fg));
        });
}

fn icon(ui: &mut egui::Ui, name: &str, color: Color32, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_icon(ui.painter(), rect, name, color);
    resp
}

fn primary_button(ui: &mut egui::Ui, pal: &ProfilePalette, text: &str, enabled: bool) -> bool {
    let w = ui.available_width();
    let fill = if !enabled { pal.border } else { pal.blue };
    let fg = if enabled {
        Color32::WHITE
    } else {
        pal.text_muted
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).size(12.5).strong().color(fg))
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(8))
            .min_size(egui::vec2(w, 34.0)),
    )
    .clicked()
}

fn ghost_button(ui: &mut egui::Ui, pal: &ProfilePalette, text: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).size(12.0).color(pal.text_sub))
            .fill(pal.surface_soft)
            .stroke(egui::Stroke::new(1.0, pal.border))
            .corner_radius(egui::CornerRadius::same(7))
            .min_size(egui::vec2(0.0, 28.0)),
    )
    .clicked()
}

fn small_primary_button(
    ui: &mut egui::Ui,
    pal: &ProfilePalette,
    text: &str,
    enabled: bool,
) -> bool {
    let fill = if enabled { pal.blue } else { pal.border };
    let fg = if enabled {
        Color32::WHITE
    } else {
        pal.text_muted
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).size(12.0).strong().color(fg))
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(7))
            .min_size(egui::vec2(0.0, 28.0)),
    )
    .clicked()
}

fn section_title(ui: &mut egui::Ui, pal: &ProfilePalette, title: &str, sub: &str) {
    ui.label(
        egui::RichText::new(title)
            .size(14.5)
            .strong()
            .color(pal.text),
    );
    if !sub.is_empty() {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(sub).size(11.5).color(pal.text_muted));
    }
    ui.add_space(10.0);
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

        // 自动加载：个人中心正在显示某页签且登录态可用但还没拉过。
        if self.profile_page_active() && self.profile_account_id().is_some() {
            let tab = self.profile.tab;
            let idle = self.profile.pending.is_none() && self.profile.revoking.is_none();
            if tab == ProfileTab::Devices && self.profile.sessions == SessionsState::Idle && idle {
                self.spawn_profile_sessions(ctx);
            }
            if tab == ProfileTab::Orders
                && matches!(self.membership.orders, membership::Load::Idle)
                && self.membership.orders_pending.is_none()
            {
                self.spawn_member_orders(ctx);
            }
            if tab == ProfileTab::Logs
                && matches!(self.membership.logs, membership::Load::Idle)
                && self.membership.logs_pending.is_none()
            {
                self.spawn_member_logs(ctx);
            }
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

        // ---- 顶部操作栏：标题 + 切换账号 / 退出账号 ----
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
            let title_color = pal.text;
            p.text(
                egui::pos2(x0, top_rect.center().y),
                egui::Align2::LEFT_CENTER,
                "个人中心",
                bold_font(&self.theme, 15.0, title_color),
                title_color,
            );

            let ops: [(&str, &str, &str); 2] = [
                ("switch", "切换账号", "switch"),
                ("logout", "退出账号", "logout"),
            ];
            let op_font = font(12.5);
            let mut widths = [0.0f32; 2];
            for (i, (_, label, _)) in ops.iter().enumerate() {
                widths[i] = 16.0 + 6.0 + measure(p, label, op_font.clone());
            }
            let total_w = widths.iter().sum::<f32>() + 22.0;
            let mut ox = x0 + cw - total_w;
            for (i, (icon_name, label, key)) in ops.iter().enumerate() {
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
                let color = if resp.hovered() {
                    pal.blue
                } else {
                    pal.text_sub
                };
                let painter = ui.painter();
                let icon_rect = Rect::from_min_size(
                    egui::pos2(ox, top_rect.center().y - 8.0),
                    egui::vec2(16.0, 16.0),
                );
                paint_icon(painter, icon_rect, icon_name, color);
                painter.text(
                    egui::pos2(ox + 15.0 + 6.0, top_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    font(12.5),
                    color,
                );
                if resp.clicked() {
                    action = match i {
                        0 => ProfileAction::SwitchAccount,
                        _ => ProfileAction::Logout,
                    };
                }
                ox += widths[i] + 22.0;
            }
        }

        // ---- 主体 ----
        let Some(stored) = self.account.account.clone() else {
            self.profile_view_signed_out(ui, &pal);
            return None;
        };
        let user = stored.user.clone();
        let sessions = self.profile.sessions.clone();
        let revoking = self.profile.revoking;

        egui::ScrollArea::vertical()
            .id_salt("markd_profile_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let vw = ui.available_width();
                let cw = (vw - SIDE_PAD * 2.0).max(360.0);
                let left_pad = ((vw - cw) * 0.5).max(0.0);
                ui.add_space(LAYOUT_TOP);
                let main_w = (cw - SIDEBAR_W - COL_GAP).max(360.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(left_pad);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        egui::vec2(SIDEBAR_W, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(SIDEBAR_W);
                            self.profile_sidebar(ui, &pal, &user, &mut action);
                        },
                    );
                    ui.add_space(COL_GAP);
                    ui.allocate_ui_with_layout(
                        egui::vec2(main_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(main_w);
                            self.profile_main(ui, &pal, &user, &sessions, revoking, &mut action);
                        },
                    );
                });
                ui.add_space(LAYOUT_BOTTOM);
            });

        // ---- 统一处理动作 ----
        match action {
            ProfileAction::None => {}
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
                self.profile.sessions = SessionsState::Idle;
                self.spawn_profile_sessions(ctx);
            }
            ProfileAction::Revoke(id) => self.spawn_profile_revoke(ctx, id),
            ProfileAction::SetTab(tab) => {
                if self.profile.tab != tab {
                    self.profile.tab = tab;
                    let show = tab == ProfileTab::Benefits;
                    if !show {
                        self.profile.selected_plan = None;
                    }
                }
            }
            ProfileAction::RefreshPlans => self.refresh_member_plans(ctx),
            ProfileAction::RefreshSnapshot => self.refresh_member_snapshot(ctx),
            ProfileAction::RefreshOrders => self.spawn_member_orders(ctx),
            ProfileAction::RefreshLogs => self.spawn_member_logs(ctx),
            ProfileAction::SelectPlan(code) => {
                self.profile.selected_plan = Some(code);
            }
            ProfileAction::Checkout(code) => {
                if let Some(plan) = self.membership.plan(&code).cloned() {
                    self.open_checkout_for_plan(&plan);
                }
            }
            ProfileAction::PayOrder(order) => self.open_checkout_for_order(order),
            ProfileAction::CancelOrder(no) => self.cancel_member_order(ctx, &no),
            ProfileAction::Redeem => self.open_redeem_dialog(),
        }
        None
    }

    /// 未登录 / 登录态失效时的占位：居中卡片 +「去登录」。
    fn profile_view_signed_out(&mut self, ui: &mut egui::Ui, pal: &ProfilePalette) {
        let avail = ui.available_rect_before_wrap();
        let c = avail.center();
        let card = Rect::from_center_size(c, egui::vec2(380.0, 210.0));
        let p = ui.painter();
        p.rect_filled(card, egui::CornerRadius::same(14), pal.surface);
        p.rect_stroke(
            card,
            egui::CornerRadius::same(14),
            egui::Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
        let icon_rect =
            Rect::from_center_size(egui::pos2(c.x, card.top() + 46.0), egui::vec2(34.0, 34.0));
        paint_icon(p, icon_rect, "shield", pal.blue);
        p.text(
            egui::pos2(c.x, card.top() + 86.0),
            egui::Align2::CENTER_CENTER,
            "尚未登录或登录状态已失效",
            bold_font(&self.theme, 15.0, pal.text),
            pal.text,
        );
        p.text(
            egui::pos2(c.x, card.top() + 110.0),
            egui::Align2::CENTER_CENTER,
            "登录后可查看会员权益、套餐订单与登录设备管理",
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
        let fill = if resp.hovered() {
            rgb(0x4a, 0x90, 0xff)
        } else {
            pal.blue
        };
        ui.painter()
            .rect_filled(btn, egui::CornerRadius::same(8), fill);
        ui.painter().text(
            btn.center(),
            egui::Align2::CENTER_CENTER,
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
    fn profile_sidebar(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        user: &markd_auth::UserDto,
        action: &mut ProfileAction,
    ) {
        sidebar_card(pal).show(ui, |ui| {
            ui.set_width(SIDEBAR_W - 32.0);
            ui.style_mut().interaction.selectable_labels = false;
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

            // ---- 头像 + 昵称 + 账号 ID ----
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
                let initial = user
                    .username
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "M".to_string());
                paint_avatar(ui.painter(), rect, pal, &self.theme, &initial);
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(&user.username)
                            .size(15.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("账号 ID：{}", user.id))
                                .size(11.0)
                                .color(pal.text_muted),
                        );
                        ui.add_space(4.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::click());
                        paint_icon(ui.painter(), rect, "copy", pal.text_muted);
                        let resp = resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("复制账号 ID");
                        if resp.clicked() {
                            *action = ProfileAction::CopyId(user.id.to_string());
                        }
                    });
                });
            });
            ui.add_space(14.0);

            // ---- 会员状态卡 ----
            let cache = self.membership.cache.as_ref();
            let is_member = self.membership.is_member();
            let tier_label = self.membership.tier_label();
            let snap = cache.map(|c| &c.snapshot);
            let (status_line, state_text, state_fg, state_bg) = match snap {
                Some(s) if is_member => {
                    let line = if s.is_lifetime {
                        "永久有效".to_string()
                    } else if let Some(exp) = s.expires_at.as_deref() {
                        format!("有效期至 {}", fmt_local_date(exp))
                    } else {
                        s.state.clone()
                    };
                    (
                        line,
                        "生效中".to_string(),
                        pal.ok_green,
                        mix(pal.surface, pal.ok_green, 0.14),
                    )
                }
                Some(s) => {
                    let line = if s.state == "expired" || s.state == "grace" {
                        "会员已到期，续费后恢复权益".to_string()
                    } else {
                        "开通会员解锁全部功能".to_string()
                    };
                    (line, "免费版".to_string(), pal.text_sub, pal.surface)
                }
                None => (
                    "开通会员解锁全部功能".to_string(),
                    "免费版".to_string(),
                    pal.text_sub,
                    pal.surface,
                ),
            };
            egui::Frame::new()
                .fill(if is_member {
                    pal.blue_soft
                } else {
                    pal.surface_soft
                })
                .stroke(egui::Stroke::new(
                    1.0,
                    if is_member { pal.blue } else { pal.border },
                ))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(SIDEBAR_W - 32.0 - 24.0);
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("当前方案")
                                .size(11.0)
                                .color(pal.text_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            chip(ui, &state_text, state_fg, state_bg);
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(&tier_label)
                            .size(14.5)
                            .strong()
                            .color(if is_member { pal.blue } else { pal.text }),
                    );
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(&status_line)
                            .size(11.0)
                            .color(pal.text_sub),
                    );
                    ui.add_space(10.0);
                    let label = if is_member {
                        "续费 / 升级"
                    } else {
                        "立即开通"
                    };
                    if primary_button(ui, pal, label, true) {
                        *action = ProfileAction::SetTab(ProfileTab::Benefits);
                    }
                });
            ui.add_space(14.0);

            // ---- 快捷导航：全部对应真实接口 ----
            let total_orders = self.membership.orders.ready().map(|l| l.total).unwrap_or(0);
            let orders_desc = if total_orders > 0 {
                format!("共 {total_orders} 笔订单")
            } else {
                "查看订单记录".to_string()
            };
            let menu: [(&str, &str, String, Option<ProfileTab>); 4] = [
                (
                    "star",
                    "会员权益",
                    "套餐与权益对比".to_string(),
                    Some(ProfileTab::Benefits),
                ),
                (
                    "file_text",
                    "我的订单",
                    orders_desc,
                    Some(ProfileTab::Orders),
                ),
                ("ticket", "兑换码", "使用兑换码开通".to_string(), None),
                (
                    "device",
                    "账号与设备",
                    "登录设备管理".to_string(),
                    Some(ProfileTab::Devices),
                ),
            ];
            for (icon_name, title, desc, target) in menu {
                let active = target == Some(self.profile.tab);
                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 46.0),
                    egui::Sense::click(),
                );
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if active {
                    ui.painter()
                        .rect_filled(rect, egui::CornerRadius::same(9), pal.blue_soft);
                } else if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, egui::CornerRadius::same(9), pal.surface_soft);
                }
                let fg = if active { pal.blue } else { pal.text };
                let sub_fg = if active { pal.blue } else { pal.text_muted };
                let ir = Rect::from_min_size(
                    egui::pos2(rect.left() + 12.0, rect.center().y - 9.0),
                    egui::vec2(18.0, 18.0),
                );
                paint_icon(ui.painter(), ir, icon_name, fg);
                ui.painter().text(
                    egui::pos2(rect.left() + 40.0, rect.center().y - 8.0),
                    egui::Align2::LEFT_CENTER,
                    title,
                    if active {
                        bold_font(&self.theme, 12.5, fg)
                    } else {
                        font(12.5)
                    },
                    fg,
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 40.0, rect.center().y + 9.0),
                    egui::Align2::LEFT_CENTER,
                    &desc,
                    font(10.5),
                    sub_fg,
                );
                paint_chevron(
                    ui.painter(),
                    egui::pos2(rect.right() - 14.0, rect.center().y),
                    5.0,
                    pal.arrow_dim,
                );
                if resp.clicked() {
                    *action = match target {
                        Some(t) => ProfileAction::SetTab(t),
                        None => ProfileAction::Redeem,
                    };
                }
                ui.add_space(2.0);
            }
        });
    }

    // ------------------------------------------------------------------------
    // 右侧主区
    // ------------------------------------------------------------------------
    #[allow(clippy::too_many_arguments)]
    fn profile_main(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        user: &markd_auth::UserDto,
        sessions: &SessionsState,
        revoking: Option<i64>,
        action: &mut ProfileAction,
    ) {
        // 页签栏
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for tab in ProfileTab::ALL {
                let active = tab == self.profile.tab;
                let text = tab.label();
                let btn =
                    egui::Button::new(egui::RichText::new(text).size(12.5).color(if active {
                        pal.blue
                    } else {
                        pal.text_sub
                    }))
                    .fill(if active {
                        pal.blue_soft
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(egui::CornerRadius::same(8))
                    .min_size(egui::vec2(0.0, 30.0));
                if ui.add(btn).clicked() && !active {
                    *action = ProfileAction::SetTab(tab);
                }
            }
        });
        ui.add_space(14.0);

        match self.profile.tab {
            ProfileTab::Benefits => self.profile_draw_benefits(ui, pal, action),
            ProfileTab::Orders => self.profile_draw_orders(ui, pal, action),
            ProfileTab::Logs => self.profile_draw_logs(ui, pal, action),
            ProfileTab::Devices => {
                self.profile_draw_devices(ui, pal, user, sessions, revoking, action)
            }
        }
    }

    // ---- 会员权益 ----
    fn profile_draw_benefits(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        action: &mut ProfileAction,
    ) {
        let is_member = self.membership.is_member();
        let snap = self.membership.snapshot().cloned();
        let tier_label = self.membership.tier_label();
        let snapshot_error = self.membership.snapshot_error.clone();

        // ---- 当前状态条 ----
        egui::Frame::new()
            .fill(if is_member {
                pal.blue_soft
            } else {
                pal.surface
            })
            .stroke(egui::Stroke::new(
                1.0,
                if is_member { pal.blue } else { pal.border },
            ))
            .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("当前方案")
                                    .size(11.5)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(6.0);
                            if is_member {
                                chip(
                                    ui,
                                    "有效会员",
                                    pal.blue,
                                    mix(pal.blue_soft, Color32::WHITE, 0.5),
                                );
                            } else if snap.as_ref().is_some_and(|s| s.state == "expired") {
                                chip(ui, "已过期", pal.danger(), pal.surface_soft);
                            } else {
                                chip(ui, "免费版", pal.text_sub, pal.surface_soft);
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(&tier_label)
                                .size(18.0)
                                .strong()
                                .color(if is_member { pal.blue } else { pal.text }),
                        );
                        ui.add_space(4.0);
                        let line = match &snap {
                            Some(s) if s.is_lifetime => "永久有效，所有会员权益已解锁".to_string(),
                            Some(s) if is_member => {
                                let exp = s
                                    .expires_at
                                    .as_deref()
                                    .map(fmt_local_time)
                                    .unwrap_or_default();
                                let name = s.plan_name.clone().unwrap_or_default();
                                if exp.is_empty() {
                                    format!("{name} · 会员权益已生效")
                                } else {
                                    format!("{name} · 有效期至 {exp}")
                                }
                            }
                            Some(s) if s.state == "expired" => {
                                "会员已到期，续费或使用兑换码后立即恢复权益".to_string()
                            }
                            _ => "开通会员后解锁全部高级功能".to_string(),
                        };
                        ui.label(egui::RichText::new(line).size(12.0).color(pal.text_sub));
                        if let Some(err) = snapshot_error.as_deref() {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!("会员状态同步失败：{err}"))
                                    .size(11.0)
                                    .color(pal.danger()),
                            );
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if ghost_button(ui, pal, "刷新状态", true) {
                            *action = ProfileAction::RefreshSnapshot;
                        }
                        ui.add_space(6.0);
                        if ghost_button(ui, pal, "使用兑换码", true) {
                            *action = ProfileAction::Redeem;
                        }
                    });
                });
            });
        ui.add_space(16.0);

        // ---- 套餐列表 ----
        match &self.membership.plans {
            membership::Load::Idle | membership::Load::Loading => {
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
                    .inner_margin(egui::Margin::same(20))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new("正在加载会员套餐…")
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    });
            }
            membership::Load::Failed(err) => {
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
                    .inner_margin(egui::Margin::same(20))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!("套餐加载失败：{err}"))
                                .size(12.5)
                                .color(pal.danger()),
                        );
                        ui.add_space(8.0);
                        if ghost_button(ui, pal, "重试", true) {
                            *action = ProfileAction::RefreshPlans;
                        }
                    });
            }
            membership::Load::Ready(_) => {
                let plans = self.membership.paid_plans();
                let current_plan = snap.as_ref().and_then(|s| s.plan_code.clone());
                let selected = self
                    .profile
                    .selected_plan
                    .clone()
                    .filter(|c| plans.iter().any(|p| &p.code == c))
                    .or_else(|| {
                        current_plan
                            .clone()
                            .filter(|c| plans.iter().any(|p| &p.code == c))
                    })
                    .or_else(|| {
                        plans
                            .iter()
                            .find(|p| p.badge.as_deref() == Some("推荐"))
                            .map(|p| p.code.clone())
                    })
                    .or_else(|| plans.first().map(|p| p.code.clone()));

                section_title(
                    ui,
                    pal,
                    "选择套餐",
                    "价格与时长来自服务端实时配置；兑换码支付，一次购买立即生效。",
                );
                let cols = 2usize;
                for chunk in plans.chunks(cols) {
                    ui.horizontal(|ui| {
                        let gap = 12.0;
                        let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
                        for plan in chunk {
                            let sel = selected.as_deref() == Some(plan.code.as_str());
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(w, 128.0), egui::Sense::click());
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let p = ui.painter();
                            p.rect_filled(
                                rect,
                                egui::CornerRadius::same(12),
                                if sel { pal.blue_soft } else { pal.surface },
                            );
                            p.rect_stroke(
                                rect,
                                egui::CornerRadius::same(12),
                                egui::Stroke::new(
                                    if sel { 1.6 } else { 1.0 },
                                    if sel { pal.blue } else { pal.border },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let x = rect.left() + 16.0;
                            let mut y = rect.top() + 16.0;
                            p.text(
                                egui::pos2(x, y),
                                egui::Align2::LEFT_CENTER,
                                &plan.name,
                                bold_font(&self.theme, 13.5, pal.text),
                                pal.text,
                            );
                            if let Some(badge) = plan.badge.as_deref().filter(|b| !b.is_empty()) {
                                let bw = 12.0 + badge.chars().count() as f32 * 10.5;
                                let br = Rect::from_min_size(
                                    egui::pos2(rect.right() - 14.0 - bw, y - 9.0),
                                    egui::vec2(bw, 18.0),
                                );
                                p.rect_filled(br, egui::CornerRadius::same(5), pal.gold_soft());
                                p.text(
                                    br.center(),
                                    egui::Align2::CENTER_CENTER,
                                    badge,
                                    font(10.0),
                                    pal.gold(),
                                );
                            }
                            y += 28.0;
                            let price = markd_auth::format_cents(plan.price_cents);
                            p.text(
                                egui::pos2(x, y + 4.0),
                                egui::Align2::LEFT_CENTER,
                                &price,
                                bold_font(&self.theme, 21.0, if sel { pal.blue } else { pal.text }),
                                if sel { pal.blue } else { pal.text },
                            );
                            let pw = measure(p, &price, bold_font(&self.theme, 21.0, pal.text));
                            let cycle = match plan.billing_cycle.as_str() {
                                "month" => "/月",
                                "quarter" => "/季",
                                "year" => "/年",
                                "lifetime" => " 一次性",
                                _ => "",
                            };
                            p.text(
                                egui::pos2(x + pw + 4.0, y + 9.0),
                                egui::Align2::LEFT_CENTER,
                                cycle,
                                font(11.0),
                                pal.text_muted,
                            );
                            if let Some(orig) =
                                plan.original_price_cents.filter(|&o| o > plan.price_cents)
                            {
                                let ot = markd_auth::format_cents(orig);
                                let ow = measure(p, &ot, font(11.0));
                                let ox = rect.right() - 14.0 - ow;
                                p.text(
                                    egui::pos2(ox, y + 6.0),
                                    egui::Align2::LEFT_CENTER,
                                    &ot,
                                    font(11.0),
                                    pal.text_muted,
                                );
                                p.line_segment(
                                    [egui::pos2(ox, y + 6.0), egui::pos2(ox + ow, y + 6.0)],
                                    egui::Stroke::new(1.0, pal.text_muted),
                                );
                            }
                            y += 30.0;
                            let sub = match plan.per_day_cents() {
                                Some(per) => format!(
                                    "约 {} / 天 · {}",
                                    markd_auth::format_cents(per),
                                    match plan.duration_days {
                                        Some(d) if d > 0 => format!("有效期 {d} 天"),
                                        _ => "永久有效".to_string(),
                                    }
                                ),
                                None => "永久有效".to_string(),
                            };
                            p.text(
                                egui::pos2(x, y),
                                egui::Align2::LEFT_CENTER,
                                &sub,
                                font(11.0),
                                pal.text_sub,
                            );
                            y += 18.0;
                            if !plan.description.is_empty() {
                                p.text(
                                    egui::pos2(x, y),
                                    egui::Align2::LEFT_CENTER,
                                    plan.description.as_str(),
                                    font(10.5),
                                    pal.text_muted,
                                );
                            }
                            if resp.clicked() {
                                *action = ProfileAction::SelectPlan(plan.code.clone());
                            }
                            ui.add_space(gap);
                        }
                    });
                    ui.add_space(10.0);
                }

                // 下单按钮
                if let Some(code) = selected {
                    if let Some(plan) = self.membership.plan(&code) {
                        let is_lifetime_member = snap.as_ref().is_some_and(|s| s.is_lifetime);
                        let blocked = plan.billing_cycle == "lifetime" && is_lifetime_member;
                        let prefix = if is_member {
                            "立即续费"
                        } else {
                            "立即开通"
                        };
                        let label = if blocked {
                            "您已是终身会员，无需再次购买".to_string()
                        } else {
                            format!(
                                "{prefix} {} · {}",
                                plan.name,
                                markd_auth::format_cents(plan.price_cents)
                            )
                        };
                        if primary_button(ui, pal, &label, !blocked) {
                            *action = ProfileAction::Checkout(code);
                        }
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "支持模拟支付渠道（开发联调）；正式支付渠道由服务端配置下发。",
                            )
                            .size(11.0)
                            .color(pal.text_muted),
                        );
                    }
                }
                ui.add_space(18.0);

                // ---- 权益对比 ----
                if let Some(free) = self.membership.free_plan() {
                    let pro = plans.first().copied();
                    section_title(
                        ui,
                        pal,
                        "会员权益对比",
                        "免费版与会员版差异来自服务端权益配置。",
                    );
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(egui::Stroke::new(1.0, pal.border))
                        .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
                        .inner_margin(egui::Margin::symmetric(18, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let w = ui.available_width();
                            egui::Grid::new("markd_profile_benefit_grid")
                                .num_columns(3)
                                .spacing([12.0, 9.0])
                                .min_col_width(0.0)
                                .show(ui, |ui| {
                                    let c1 = w * 0.5;
                                    let c2 = w * 0.24;
                                    let c3 = w * 0.24;
                                    ui.add_sized(
                                        [c1, 20.0],
                                        egui::Label::new(
                                            egui::RichText::new("权益项")
                                                .size(12.0)
                                                .color(pal.text_muted),
                                        ),
                                    );
                                    ui.add_sized(
                                        [c2, 20.0],
                                        egui::Label::new(
                                            egui::RichText::new(free.name.as_str())
                                                .size(12.0)
                                                .color(pal.text_muted),
                                        ),
                                    );
                                    ui.add_sized(
                                        [c3, 20.0],
                                        egui::Label::new(
                                            egui::RichText::new(
                                                pro.map(|p| p.name.as_str()).unwrap_or("会员版"),
                                            )
                                            .size(12.0)
                                            .strong()
                                            .color(pal.blue),
                                        ),
                                    );
                                    ui.end_row();
                                    for ff in &free.features {
                                        let pf = pro.and_then(|p| {
                                            p.features
                                                .iter()
                                                .find(|x| x.feature_key == ff.feature_key)
                                        });
                                        ui.add_sized(
                                            [c1, 20.0],
                                            egui::Label::new(
                                                egui::RichText::new(&ff.name)
                                                    .size(12.5)
                                                    .color(pal.text),
                                            ),
                                        );
                                        ui.add_sized(
                                            [c2, 20.0],
                                            egui::Label::new(
                                                egui::RichText::new(feature_value_raw(
                                                    ff.enabled,
                                                    &ff.kind,
                                                    ff.quota_limit,
                                                    ff.quota_period.as_deref().unwrap_or("month"),
                                                ))
                                                .size(12.0)
                                                .color(pal.text_sub),
                                            ),
                                        );
                                        let (pv, fg) = match pf {
                                            Some(pf) => (
                                                feature_value_raw(
                                                    pf.enabled,
                                                    &pf.kind,
                                                    pf.quota_limit,
                                                    pf.quota_period.as_deref().unwrap_or("month"),
                                                ),
                                                if pf.enabled { pal.blue } else { pal.text_muted },
                                            ),
                                            None => ("—".to_string(), pal.text_muted),
                                        };
                                        ui.add_sized(
                                            [c3, 20.0],
                                            egui::Label::new(
                                                egui::RichText::new(pv)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(fg),
                                            ),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                }
            }
        }
    }

    // ---- 我的订单 ----
    fn profile_draw_orders(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        action: &mut ProfileAction,
    ) {
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(egui::Stroke::new(1.0, pal.border))
            .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("我的订单")
                            .size(14.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, pal, "刷新", true) {
                            *action = ProfileAction::RefreshOrders;
                        }
                    });
                });
                ui.add_space(12.0);

                match &self.membership.orders {
                    membership::Load::Idle | membership::Load::Loading => {
                        ui.label(
                            egui::RichText::new("正在加载订单…")
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    }
                    membership::Load::Failed(err) => {
                        ui.label(
                            egui::RichText::new(format!("订单加载失败：{err}"))
                                .size(12.5)
                                .color(pal.danger()),
                        );
                    }
                    membership::Load::Ready(list) if list.items.is_empty() => {
                        ui.add_space(14.0);
                        ui.vertical_centered(|ui| {
                            ui.add_space(18.0);
                            icon(ui, "file_text", pal.text_muted, 30.0);
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("暂无订单记录")
                                    .size(13.0)
                                    .color(pal.text_sub),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "在「会员权益」选择套餐并完成支付后，订单会显示在这里",
                                )
                                .size(11.5)
                                .color(pal.text_muted),
                            );
                            ui.add_space(18.0);
                        });
                    }
                    membership::Load::Ready(list) => {
                        for (i, order) in list.items.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(8.0);
                            }
                            soft_box(pal).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(
                                                order
                                                    .plan_name
                                                    .clone()
                                                    .unwrap_or_else(|| order.subject.clone()),
                                            )
                                            .size(13.0)
                                            .strong()
                                            .color(pal.text),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "订单号 {} · {} · {}",
                                                order.out_trade_no,
                                                fmt_local_time(&order.created_at),
                                                markd_auth::channel_label(&order.channel)
                                            ))
                                            .size(11.0)
                                            .color(pal.text_muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let (fg, bg) = match order.status.as_str() {
                                                "paid" => (
                                                    pal.ok_green,
                                                    mix(pal.surface_soft, pal.ok_green, 0.14),
                                                ),
                                                "pending" => (
                                                    pal.warn,
                                                    mix(pal.surface_soft, pal.warn, 0.14),
                                                ),
                                                "failed" => (
                                                    pal.danger(),
                                                    mix(pal.surface_soft, pal.danger(), 0.12),
                                                ),
                                                _ => (pal.text_muted, pal.surface_soft),
                                            };
                                            chip(ui, &order.status_label(), fg, bg);
                                            ui.add_space(8.0);
                                            ui.label(
                                                egui::RichText::new(markd_auth::format_cents(
                                                    order.amount_cents,
                                                ))
                                                .size(14.0)
                                                .strong()
                                                .color(pal.text),
                                            );
                                            if order.is_pending() {
                                                ui.add_space(10.0);
                                                if small_primary_button(ui, pal, "去支付", true)
                                                {
                                                    *action =
                                                        ProfileAction::PayOrder(order.clone());
                                                }
                                                ui.add_space(6.0);
                                                if ghost_button(ui, pal, "取消订单", true) {
                                                    *action = ProfileAction::CancelOrder(
                                                        order.out_trade_no.clone(),
                                                    );
                                                }
                                            }
                                        },
                                    );
                                });
                            });
                        }
                    }
                }
            });
    }

    // ---- 会员流水 ----
    fn profile_draw_logs(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        action: &mut ProfileAction,
    ) {
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(egui::Stroke::new(1.0, pal.border))
            .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("会员流水")
                            .size(14.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, pal, "刷新", true) {
                            *action = ProfileAction::RefreshLogs;
                        }
                    });
                });
                ui.add_space(12.0);
                match &self.membership.logs {
                    membership::Load::Idle | membership::Load::Loading => {
                        ui.label(
                            egui::RichText::new("正在加载会员流水…")
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    }
                    membership::Load::Failed(err) => {
                        ui.label(
                            egui::RichText::new(format!("流水加载失败：{err}"))
                                .size(12.5)
                                .color(pal.danger()),
                        );
                    }
                    membership::Load::Ready(list) if list.items.is_empty() => {
                        ui.add_space(14.0);
                        ui.vertical_centered(|ui| {
                            ui.add_space(18.0);
                            icon(ui, "clock", pal.text_muted, 30.0);
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("暂无会员变更记录")
                                    .size(13.0)
                                    .color(pal.text_sub),
                            );
                            ui.add_space(18.0);
                        });
                    }
                    membership::Load::Ready(list) => {
                        for (i, log) in list.items.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(6.0);
                            }
                            soft_box(pal).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let days = log.delta_days.unwrap_or(0);
                                    let delta = if days > 0 {
                                        format!("+{days} 天")
                                    } else if days < 0 {
                                        format!("{days} 天")
                                    } else {
                                        "—".to_string()
                                    };
                                    chip(ui, &log.event_label(), pal.blue, pal.blue_soft);
                                    ui.add_space(8.0);
                                    let remark = if log.remark.trim().is_empty() {
                                        log.operator.as_str()
                                    } else {
                                        log.remark.as_str()
                                    };
                                    ui.label(
                                        egui::RichText::new(remark).size(12.0).color(pal.text),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(egui::RichText::new(delta).size(12.0).strong().color(
                                        if days >= 0 {
                                            pal.ok_green
                                        } else {
                                            pal.danger()
                                        },
                                    ));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(fmt_local_time(
                                                    &log.created_at,
                                                ))
                                                .size(11.0)
                                                .color(pal.text_muted),
                                            );
                                        },
                                    );
                                });
                            });
                        }
                    }
                }
            });
    }

    // ---- 账号与设备 ----
    #[allow(clippy::too_many_arguments)]
    fn profile_draw_devices(
        &self,
        ui: &mut egui::Ui,
        pal: &ProfilePalette,
        user: &markd_auth::UserDto,
        sessions: &SessionsState,
        revoking: Option<i64>,
        action: &mut ProfileAction,
    ) {
        let list: Vec<SessionDto> = match sessions {
            SessionsState::Loaded(l) => l.clone(),
            _ => Vec::new(),
        };
        let online = list.len();

        egui::Frame::new()
            .fill(pal.surface)
            .stroke(egui::Stroke::new(1.0, pal.border))
            .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
            .inner_margin(egui::Margin::symmetric(20, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal(|ui| {
                    let (brect, _) =
                        ui.allocate_exact_size(egui::vec2(104.0, 96.0), egui::Sense::hover());
                    paint_shield(ui.painter(), brect);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        if matches!(sessions, SessionsState::Loaded(_)) {
                            ui.label(
                                egui::RichText::new(format!("在线设备：{online} 台"))
                                    .size(15.0)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "管理已登录的账号设备；不常使用的设备可随时移除",
                                )
                                .size(12.0)
                                .color(pal.text_sub),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(format!("账号：{}", user.username))
                                    .size(15.0)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("查看并管理当前账号的登录设备")
                                    .size(12.0)
                                    .color(pal.text_sub),
                            );
                        }
                        ui.add_space(10.0);
                        if ghost_button(ui, pal, "刷新设备列表", true) {
                            *action = ProfileAction::RefreshSessions;
                        }
                    });
                });
                ui.add_space(14.0);

                ui.label(
                    egui::RichText::new("登录设备")
                        .size(13.5)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(8.0);

                match sessions {
                    SessionsState::Idle | SessionsState::Loading => {
                        ui.label(
                            egui::RichText::new("正在加载登录设备…")
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    }
                    SessionsState::Error(err) => {
                        ui.label(
                            egui::RichText::new(format!("登录设备加载失败：{err}"))
                                .size(12.5)
                                .color(pal.danger()),
                        );
                    }
                    SessionsState::Loaded(list) if list.is_empty() => {
                        ui.label(
                            egui::RichText::new("暂无登录设备")
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    }
                    SessionsState::Loaded(list) => {
                        for (i, s) in list.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(8.0);
                            }
                            soft_box(pal).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    icon(ui, "device", pal.icon, 20.0);
                                    ui.add_space(10.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(
                                                    s.device_name
                                                        .as_deref()
                                                        .filter(|d| !d.is_empty())
                                                        .unwrap_or("未知设备"),
                                                )
                                                .size(12.5)
                                                .strong()
                                                .color(pal.text),
                                            );
                                            if s.current {
                                                ui.add_space(6.0);
                                                chip(ui, "当前设备", pal.blue, pal.blue_soft);
                                            }
                                        });
                                        ui.add_space(2.0);
                                        let mut meta = Vec::new();
                                        if let Some(p) =
                                            s.platform.as_deref().filter(|p| !p.is_empty())
                                        {
                                            meta.push(p.to_string());
                                        }
                                        if let Some(ip) =
                                            s.ip_address.as_deref().filter(|ip| !ip.is_empty())
                                        {
                                            meta.push(format!("IP {ip}"));
                                        }
                                        let seen =
                                            s.last_used_at.as_deref().unwrap_or(&s.created_at);
                                        meta.push(format!("最近活跃 {}", fmt_local_time(seen)));
                                        ui.label(
                                            egui::RichText::new(meta.join(" · "))
                                                .size(11.0)
                                                .color(pal.text_muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if !s.current {
                                                let busy = revoking == Some(s.id);
                                                let label =
                                                    if busy { "下线中…" } else { "下线" };
                                                if small_primary_button(
                                                    ui,
                                                    pal,
                                                    label,
                                                    !busy && revoking.is_none(),
                                                ) {
                                                    *action = ProfileAction::Revoke(s.id);
                                                }
                                            } else {
                                                ui.add_space(6.0);
                                                ui.label(
                                                    egui::RichText::new("本机在线")
                                                        .size(11.5)
                                                        .color(pal.ok_green),
                                                );
                                            }
                                        },
                                    );
                                });
                            });
                        }
                    }
                }
            });
    }
}

/// 权益取值的纯文本：布尔 → ✓ / —；额度 → 「N 次/月」等。
fn feature_value_raw(
    enabled: bool,
    kind: &str,
    quota_limit: Option<i64>,
    quota_period: &str,
) -> String {
    if !enabled {
        return "—".to_string();
    }
    if kind == "quota" {
        let unit = match quota_period {
            "month" => "次/月",
            "day" => "次/天",
            _ => "次",
        };
        match quota_limit {
            Some(n) if n > 0 => format!("{n} {unit}"),
            _ => "不限".to_string(),
        }
    } else {
        "✓".to_string()
    }
}
