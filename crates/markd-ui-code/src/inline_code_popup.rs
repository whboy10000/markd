//! 「插入行内代码」轻弹窗：1:1 对齐参考网页 `markdown-toolbar.html` 的
//! `.icp` 弹层 —— 预设样式网格、我的样式、自定义配色/边框/圆角/字重、
//! 顶部预览条、底部提示与插入按钮、开合动画与键盘导航。

//! 行内代码样式轻弹窗（视觉 + 状态机）。
//!
//! 原先挂在 `markd-ui/src/app/inline_code_popup.rs` 里并直接 `impl MarkdApp`，
//! 导致纯 UI 状态机与 app 的文档 / 编辑器状态绑死、无法在代码域 crate 内测试。
//! 现在这里只保留 [`InlineCodePopupState`] 与 [`show`]；app 侧仅剩一层薄胶水
//! （执行插入、保存偏好、冒轻提示）。

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Margin, Pos2, Rect, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
use markd_core::inline_code::{
    InlineCodeBorder, InlineCodeCustom, InlineCodePrefs, InlineCodePreset, InlineCodeStyle,
    normalize_hex,
};
use markd_core::theme::Theme;

/// 三次贝塞尔缓动（与编辑器展开/收起动画同口径）。
fn cubic_bezier_ease(x: f32, c: (f32, f32, f32, f32)) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (x1, y1, x2, y2) = (c.0 as f64, c.1 as f64, c.2 as f64, c.3 as f64);
    let cx =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * x1 + 3.0 * (1.0 - t) * t.powi(2) * x2 + t * t * t;
    let cy =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * y1 + 3.0 * (1.0 - t) * t.powi(2) * y2 + t * t * t;
    let mut t = x as f64;
    for _ in 0..8 {
        let err = cx(t) - x as f64;
        if err.abs() < 1e-7 {
            return cy(t) as f32;
        }
        let dt = 1e-5;
        let deriv = (cx((t + dt).min(1.0)) - cx((t - dt).max(0.0))) / 2.0 / dt;
        if deriv.abs() < 1e-7 {
            break;
        }
        t = (t - err / deriv).clamp(0.0, 1.0);
    }
    cy(t) as f32
}

const W: f32 = 372.0;
const PAD_X: f32 = 14.0;
const CONTENT_W: f32 = W - PAD_X * 2.0;
const EASE_OUT: (f32, f32, f32, f32) = (0.22, 1.0, 0.36, 1.0);
const PREVIEW_TEXT: &str = "行内代码";
const SAMPLE_TEXT: &str = "const x = 1";

const TEXT_COLORS: [(&str, &str); 6] = [
    ("#db2777", "玫红"),
    ("#4f46e5", "靛紫"),
    ("#0284c7", "湖蓝"),
    ("#059669", "松绿"),
    ("#d97706", "琥珀"),
    ("#1f2937", "墨黑"),
];
const BG_COLORS: [(&str, &str); 6] = [
    ("transparent", "透明"),
    ("#eef2ff", "淡紫"),
    ("#f3f4f6", "浅灰"),
    ("#ecfdf5", "薄荷"),
    ("#fff7ed", "奶油"),
    ("#111827", "墨夜"),
];
const RADIUS_OPTS: [(u16, &str); 4] = [(4, "小"), (7, "中"), (12, "大"), (999, "胶囊")];
const BORDER_OPTS: [InlineCodeBorder; 3] = [
    InlineCodeBorder::None,
    InlineCodeBorder::Solid,
    InlineCodeBorder::Dashed,
];
const WEIGHT_OPTS: [(bool, &str); 2] = [(false, "常规"), (true, "加粗")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IcTab {
    Presets,
    Custom,
}

pub struct InlineCodePopupState {
    pub open: bool,
    tab: IcTab,
    /// 预设页选中项：预设 id 或 `"mine"`。
    preset: String,
    /// 自定义草稿（进入自定义页签时从当前选中项 seed 出来）。
    custom: Option<InlineCodeCustom>,
    /// 选区矩形（屏幕坐标）；None 时以屏幕中心为锚点。
    anchor: Option<Rect>,
    opened_at: f64,
    pub closing_at: Option<f64>,
    popup_rect: Rect,
    above: bool,
    /// 当前页签 / 「我的样式」是否可用（每帧从配置同步，供绘制与点击判定）。
    has_mine_snapshot: bool,
    /// 早间按键拦截（`handle_shortcuts` 在编辑器之前消费事件，避免 Enter / 方向键
    /// 落进背后的 TextEdit）；由 `show` 当帧取走。
    pub pending_enter: bool,
    pub pending_escape: bool,
    pub pending_step: i32,
}

impl Default for InlineCodePopupState {
    fn default() -> Self {
        Self {
            open: false,
            tab: IcTab::Presets,
            preset: "default".into(),
            custom: None,
            anchor: None,
            opened_at: 0.0,
            closing_at: None,
            popup_rect: Rect::NOTHING,
            above: false,
            has_mine_snapshot: false,
            pending_enter: false,
            pending_escape: false,
            pending_step: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    Preset(InlineCodePreset),
    Mine,
    Custom,
}

impl InlineCodePopupState {
    /// 按持久化偏好恢复上次页签 / 选中项（对齐网页 `icOpenPopover`）。
    pub fn open(&mut self, prefs: &InlineCodePrefs, anchor: Option<Rect>, now: f64) {
        let prefs = prefs.clone().sanitized();
        let saved = prefs.custom.clone();
        self.custom = None;
        self.preset = "default".into();
        self.tab = IcTab::Presets;
        if prefs.last == "__custom__"
            && let Some(c) = saved.clone()
        {
            self.tab = IcTab::Custom;
            self.custom = Some(c);
        } else if prefs.last == "mine" && saved.is_some() {
            self.preset = "mine".into();
        } else if let Some(p) = InlineCodePreset::from_id(&prefs.last) {
            self.preset = p.id().into();
        }
        self.anchor = anchor;
        self.open = true;
        self.opened_at = now;
        self.closing_at = None;
        self.pending_enter = false;
        self.pending_escape = false;
        self.pending_step = 0;
    }

    pub fn close(&mut self, now: f64) {
        if self.open && self.closing_at.is_none() {
            self.closing_at = Some(now);
            self.pending_enter = false;
            self.pending_escape = false;
            self.pending_step = 0;
        }
    }

    pub fn close_now(&mut self) {
        self.open = false;
        self.closing_at = None;
    }

    pub fn is_active(&self) -> bool {
        self.open
    }

    fn current_draft(&self, prefs: &InlineCodePrefs) -> Pick {
        if self.tab == IcTab::Custom && self.custom.is_some() {
            return Pick::Custom;
        }
        if self.preset == "mine" && prefs.custom.is_some() {
            return Pick::Mine;
        }
        let p = InlineCodePreset::from_id(&self.preset).unwrap_or(InlineCodePreset::Default);
        Pick::Preset(p)
    }

    fn draft_style(&self, prefs: &InlineCodePrefs) -> InlineCodeStyle {
        match self.current_draft(prefs) {
            Pick::Custom => {
                InlineCodeStyle::Custom(self.custom.clone().unwrap_or_default().sanitized())
            }
            Pick::Mine => {
                InlineCodeStyle::Custom(prefs.custom.clone().unwrap_or_default().sanitized())
            }
            Pick::Preset(p) => InlineCodeStyle::Preset(p),
        }
    }

    fn current_custom(&self, prefs: &InlineCodePrefs) -> InlineCodeCustom {
        if let Some(c) = &self.custom {
            return c.clone().sanitized();
        }
        if self.preset == "mine"
            && let Some(c) = &prefs.custom
        {
            return c.clone().sanitized();
        }
        InlineCodePreset::from_id(&self.preset)
            .unwrap_or(InlineCodePreset::Default)
            .seed()
            .sanitized()
    }

    fn set_tab(&mut self, tab: IcTab, prefs: &InlineCodePrefs) {
        if self.tab == tab {
            return;
        }
        if tab == IcTab::Custom {
            if self.custom.is_none() {
                self.custom = Some(self.current_custom(prefs));
            }
            self.tab = IcTab::Custom;
        } else {
            self.tab = IcTab::Presets;
            if self.preset == "mine" && prefs.custom.is_none() {
                self.preset = "default".into();
            }
        }
    }

    fn height(&self, has_mine: bool) -> f32 {
        match self.tab {
            IcTab::Presets => {
                let body = if has_mine { 186.0 } else { 158.0 };
                13.0 + 30.0 + 10.0 + 40.0 + 9.0 + 33.0 + 9.0 + body + 50.0 + 12.0
            }
            IcTab::Custom => 13.0 + 30.0 + 10.0 + 40.0 + 9.0 + 33.0 + 9.0 + 173.0 + 50.0 + 12.0,
        }
    }
}

struct Pal {
    dark: bool,
    bg: Color32,
    line: Color32,
    ink: Color32,
    soft: Color32,
    muted: Color32,
    soft_line: Color32,
    tabon: Color32,
    card: Color32,
    card_hover: Color32,
    pill: Color32,
    pill_line: Color32,
    primary: Color32,
    primary2: Color32,
}

fn pal(theme: &Theme) -> Pal {
    let dark = theme.kind.is_dark();
    if dark {
        Pal {
            dark,
            bg: Color32::from_rgba_unmultiplied(22, 28, 48, 249),
            line: Color32::from_rgba_unmultiplied(139, 147, 255, 66),
            ink: Color32::from_rgb(0xe7, 0xeb, 0xf5),
            soft: Color32::from_rgb(0xa7, 0xb1, 0xca),
            muted: Color32::from_rgb(0x87, 0x92, 0xae),
            soft_line: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            tabon: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            card: Color32::from_rgba_unmultiplied(255, 255, 255, 9),
            card_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 19),
            pill: Color32::from_rgba_unmultiplied(255, 255, 255, 13),
            pill_line: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
            primary: Color32::from_rgb(0x8b, 0x93, 0xff),
            primary2: Color32::from_rgb(0xa7, 0x8b, 0xfa),
        }
    } else {
        Pal {
            dark,
            bg: Color32::from_rgba_unmultiplied(255, 255, 255, 249),
            line: Color32::from_rgba_unmultiplied(99, 102, 241, 51),
            ink: Color32::from_rgb(0x1b, 0x22, 0x33),
            soft: Color32::from_rgb(0x5f, 0x6a, 0x85),
            muted: Color32::from_rgb(0x7f, 0x89, 0xa3),
            soft_line: Color32::from_rgba_unmultiplied(20, 30, 60, 23),
            tabon: Color32::WHITE,
            card: Color32::from_rgba_unmultiplied(255, 255, 255, 184),
            card_hover: Color32::WHITE,
            pill: Color32::from_rgba_unmultiplied(20, 30, 60, 12),
            pill_line: Color32::from_rgba_unmultiplied(20, 30, 60, 24),
            // 1:1 对齐参考网页 `--primary:#6366f1; --primary-2:#8b5cf6;`。
            primary: Color32::from_rgb(0x63, 0x66, 0xf1),
            primary2: Color32::from_rgb(0x8b, 0x5c, 0xf6),
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

fn with_a(c: Color32, a: impl Into<f32>) -> Color32 {
    let t: f32 = a.into();
    let alpha = (t * c.a() as f32).clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn rgb_hex(v: &str) -> Color32 {
    let h = normalize_hex(v).unwrap_or_else(|| "#000000".into());
    let [r, g, b] = crate::ast::parse_hex_rgb(&h).unwrap_or([0, 0, 0]);
    Color32::from_rgb(r, g, b)
}

fn hex_of(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn font(size: f32, bold: bool) -> FontId {
    let fam = if bold {
        FontFamily::Name("markd-bold".into())
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, fam)
}

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn txt(p: &egui::Painter, pos: Pos2, align: Align2, s: &str, f: FontId, color: Color32) {
    p.text(pos, align, s, f, color);
}

fn text_w(ctx: &egui::Context, s: &str, f: FontId) -> f32 {
    ctx.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(s.to_string(), f, Color32::WHITE)
            .size()
            .x
    })
}

fn hit(ui: &Ui, rect: Rect, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Response {
    ui.interact(rect, ui.scope_id().with(key), egui::Sense::click())
}

fn hover_cursor(resp: egui::Response) -> egui::Response {
    if resp.hovered() {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn gradient_btn(p: &egui::Painter, rect: Rect, radius: u8, c0: Color32, c1: Color32) {
    for sh in crate::inline_code::gradient_round_rect_shapes(rect, radius as f32, c0, c1) {
        p.add(sh);
    }
}

fn star_points(center: Pos2, r_out: f32, r_in: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { r_out } else { r_in };
        pts.push(Pos2::new(
            center.x + r * ang.cos(),
            center.y + r * ang.sin(),
        ));
    }
    pts
}

/// 绘制一张弹窗外的指向箭头（菱形）。
fn paint_arrow(
    ctx: &egui::Context,
    layer: egui::LayerId,
    pal: &Pal,
    panel: Rect,
    above: bool,
    ax: f32,
) {
    let p = ctx.layer_painter(layer);
    let s = 11.0_f32;
    let cx = panel.left() + ax.clamp(22.0, W - 22.0);
    let cy = if above {
        panel.bottom() + 3.0
    } else {
        panel.top() - 3.0
    };
    let pts = vec![
        Pos2::new(cx, cy - s * 0.5),
        Pos2::new(cx + s * 0.5, cy),
        Pos2::new(cx, cy + s * 0.5),
        Pos2::new(cx - s * 0.5, cy),
    ];
    p.add(Shape::convex_polygon(
        pts,
        pal.bg,
        Stroke::new(1.0, pal.line),
    ));
}

/// 绘制四种小图标：代码 `<>`、关闭 ×、预设网格、滑杆。
fn paint_icon(p: &egui::Painter, rect: Rect, kind: u8, color: Color32) {
    // 网页 `IC_SVG` 都是 24×24 viewBox / stroke-width 1.9，按同样比例映射到 rect。
    let s = rect.width() / 24.0;
    let pt = |x: f32, y: f32| Pos2::new(rect.left() + x * s, rect.top() + y * s);
    let stroke = Stroke::new(1.9 * s, color);
    match kind {
        0 => {
            // inline: m9 7.2-4.7 4.8L9 16.8M15 7.2l4.7 4.8L15 16.8
            p.line_segment([pt(9.0, 7.2), pt(4.3, 12.0)], stroke);
            p.line_segment([pt(4.3, 12.0), pt(9.0, 16.8)], stroke);
            p.line_segment([pt(15.0, 7.2), pt(19.7, 12.0)], stroke);
            p.line_segment([pt(19.7, 12.0), pt(15.0, 16.8)], stroke);
        }
        1 => {
            // close: m6 6 12 12M18 6 6 18
            p.line_segment([pt(6.0, 6.0), pt(18.0, 18.0)], stroke);
            p.line_segment([pt(18.0, 6.0), pt(6.0, 18.0)], stroke);
        }
        2 => {
            // grid: 四个 7×7 圆角方块
            for (x, y) in [(3.5, 3.5), (13.5, 3.5), (3.5, 13.5), (13.5, 13.5)] {
                let r = Rect::from_min_size(pt(x, y), Vec2::splat(7.0 * s));
                p.rect_stroke(r, 1.8 * s, stroke, StrokeKind::Middle);
            }
        }
        3 => {
            // sliders: M4 7h9.5M18.5 7H20M4 17h1.5M10.5 17H20 + circles
            p.line_segment([pt(4.0, 7.0), pt(13.5, 7.0)], stroke);
            p.line_segment([pt(18.5, 7.0), pt(20.0, 7.0)], stroke);
            p.line_segment([pt(4.0, 17.0), pt(5.5, 17.0)], stroke);
            p.line_segment([pt(10.5, 17.0), pt(20.0, 17.0)], stroke);
            p.circle_stroke(pt(16.0, 7.0), 2.0 * s, stroke);
            p.circle_stroke(pt(8.0, 17.0), 2.0 * s, stroke);
        }
        _ => {}
    }
}

fn parse_rgb_hex(v: &str) -> [u8; 3] {
    let c = rgb_hex(v);
    [c.r(), c.g(), c.b()]
}

/// 自定义页签一行：左侧标签，右侧用闭包自绘控件。返回整行矩形。
fn custom_row(full: Rect, p: &egui::Painter, pal: &Pal, top: f32, label: &str) -> (f32, f32) {
    let y = full.top() + top;
    txt(
        p,
        Pos2::new(full.left() + PAD_X, y + 14.5),
        Align2::LEFT_CENTER,
        label,
        font(10.5, true),
        pal.soft,
    );
    (y, full.left() + PAD_X + 56.0)
}

fn swatch_row(
    ui: &mut Ui,
    p: &egui::Painter,
    pal: &Pal,
    theme: &Theme,
    row_y: f32,
    x0: f32,
    colors: &[(&str, &str)],
    current: &str,
    is_bg: bool,
    key: &'static str,
) -> Option<String> {
    let mut changed: Option<String> = None;
    for (i, (hex, _name)) in colors.iter().enumerate() {
        let cx = x0 + 11.5 + i as f32 * 28.0;
        let center = Pos2::new(cx, row_y + 14.5);
        let rect = Rect::from_center_size(center, Vec2::splat(23.0));
        let resp = hit(ui, rect.expand(2.5), (key, i));
        let hovered = resp.hovered();
        let on = if is_bg {
            current.eq_ignore_ascii_case(hex)
        } else {
            current.eq_ignore_ascii_case(hex)
        };
        let cy = center.y + if hovered { -1.0 } else { 0.0 };
        let c = Pos2::new(center.x, cy);
        let r = if hovered { 12.2 } else { 11.5 };
        if *hex == "transparent" {
            p.rect_filled(
                Rect::from_center_size(c, Vec2::splat(23.0)),
                r,
                mix(pal.card, pal.muted, 0.10),
            );
            let seg = Stroke::new(1.8, Color32::from_rgb(0xef, 0x44, 0x44));
            p.line_segment([c + Vec2::new(-6.5, 6.5), c + Vec2::new(6.5, -6.5)], seg);
            p.circle_stroke(c, r, Stroke::new(1.0, pal.pill_line));
        } else {
            p.circle_filled(c, r, rgb_hex(hex));
            p.circle_stroke(
                c,
                r,
                Stroke::new(
                    1.0,
                    if pal.dark {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                    } else {
                        Color32::from_rgba_unmultiplied(20, 30, 60, 26)
                    },
                ),
            );
        }
        if on {
            p.circle_filled(c, r + 4.0, with_a(pal.primary, 0.24_f32));
            p.circle_stroke(c, r + 4.0, Stroke::new(2.0, pal.primary));
        }
        if hover_cursor(resp).clicked() {
            changed = Some((*hex).to_string());
        }
    }
    // 自定义取色按钮（彩虹圈 + 加号），弹出项目统一拾色器小窗口。
    let cx = x0 + 11.5 + colors.len() as f32 * 28.0;
    let center = Pos2::new(cx, row_y + 14.5);
    let rect = Rect::from_center_size(center, Vec2::splat(23.0));
    let cur_hex = if current.eq_ignore_ascii_case("transparent") {
        "#eef2ff".to_string()
    } else {
        normalize_hex(current).unwrap_or_else(|| "#db2777".into())
    };
    let matches = colors.iter().any(|(h, _)| h.eq_ignore_ascii_case(current));
    let mut rgb = parse_rgb_hex(&cur_hex);
    let ring_resp = hit(ui, rect.expand(2.5), (key, 99usize));
    let popup_open_id = egui::Id::unique(("icp_custom_color_open", key));
    let mut open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(popup_open_id).unwrap_or(false));
    if ring_resp.clicked() {
        open = !open;
    }
    let picked = markd_ui_color_picker::popup(
        &ring_resp,
        &mut open,
        ("icp_custom_color", key),
        theme,
        &mut rgb,
    );
    ui.ctx().data_mut(|d| d.insert_temp(popup_open_id, open));
    let ring = [
        Color32::from_rgb(0xf4, 0x3f, 0x5e),
        Color32::from_rgb(0xf5, 0x9e, 0x0b),
        Color32::from_rgb(0x22, 0xc5, 0x5e),
        Color32::from_rgb(0x06, 0xb6, 0xd4),
        Color32::from_rgb(0x63, 0x66, 0xf1),
        Color32::from_rgb(0xd9, 0x46, 0xef),
    ];
    for i in 0..24 {
        let a0 = i as f32 / 24.0 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / 24.0 * std::f32::consts::TAU + 0.015;
        let c = ring[(i * ring.len() / 24) % ring.len()];
        let pts = vec![
            center,
            center + Vec2::new(a0.cos(), a0.sin()) * 11.5,
            center + Vec2::new(a1.cos(), a1.sin()) * 11.5,
        ];
        p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    }
    p.circle_filled(center, 8.2, pal.bg);
    p.circle_filled(center, 7.0, pal.primary);
    txt(
        p,
        center,
        Align2::CENTER_CENTER,
        "+",
        font(11.0, true),
        Color32::WHITE,
    );
    if !matches {
        p.circle_stroke(center, 14.5, Stroke::new(2.0, pal.primary));
    }
    if picked.changed {
        changed = Some(hex_of(rgb));
    }
    changed
}

fn seg_row(
    ui: &Ui,
    p: &egui::Painter,
    pal: &Pal,
    row_y: f32,
    x0: f32,
    items: &[(String, bool)],
    key: &'static str,
) -> Option<usize> {
    let mut picked = None;
    let seg_w: f32 = items
        .iter()
        .map(|(label, _)| text_w(ui.ctx(), label, font(10.5, true)) + 18.0)
        .sum::<f32>()
        + 4.0
        + (items.len().saturating_sub(1)) as f32 * 2.0;
    let rect = Rect::from_min_size(Pos2::new(x0, row_y + 1.5), Vec2::new(seg_w, 27.0));
    p.rect_filled(rect, 8.0, pal.pill);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, pal.pill_line),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + 2.0;
    for (i, (label, on)) in items.iter().enumerate() {
        let w = text_w(ui.ctx(), label, font(10.5, true)) + 18.0;
        let r = Rect::from_min_size(Pos2::new(x, rect.top() + 2.0), Vec2::new(w, 23.0));
        let resp = hit(ui, r, (key, i));
        if *on {
            p.rect_filled(r, 6.0, pal.tabon);
            p.rect_stroke(
                r,
                6.0,
                Stroke::new(1.0, with_a(pal.primary, 0.18_f32)),
                StrokeKind::Inside,
            );
        }
        txt(
            p,
            r.center(),
            Align2::CENTER_CENTER,
            label,
            font(10.5, true),
            if *on {
                pal.primary
            } else if resp.hovered() {
                pal.ink
            } else {
                pal.soft
            },
        );
        if hover_cursor(resp).clicked() {
            picked = Some(i);
        }
        x += w + 2.0;
    }
    picked
}

/// 主绘制入口。返回 (是否关闭, 是否应用插入, 应用时使用的样式与提示)。
pub struct PopupOutcome {
    pub style: Option<InlineCodeStyle>,
    pub from_custom: bool,
    pub preset_name: String,
    pub close: bool,
}

/// 每帧在更新循环末尾调用：绘制弹窗、处理键盘与外部点击。
pub fn show(
    ctx: &egui::Context,
    theme: &Theme,
    state: &mut InlineCodePopupState,
    prefs: &mut InlineCodePrefs,
) -> PopupOutcome {
    let now = ctx.input(|i| i.time);
    let mut outcome = PopupOutcome {
        style: None,
        from_custom: false,
        preset_name: String::new(),
        close: false,
    };
    if !state.open {
        return outcome;
    }
    let prefs_san = prefs.clone().sanitized();
    let has_mine = prefs_san.custom.is_some();
    state.has_mine_snapshot = has_mine;

    // 关闭动画结束。
    if let Some(t0) = state.closing_at
        && now - t0 >= 0.2
    {
        state.close_now();
        return outcome;
    }

    // 面板定位：优先放在选区下方，空间不够翻到上方。
    let screen = ctx.content_rect();
    let h = state.height(has_mine);
    let anchor = state.anchor.unwrap_or_else(|| {
        Rect::from_center_size(
            Pos2::new(screen.center().x, screen.center().y + 40.0),
            Vec2::splat(1.0),
        )
    });
    let gap = 12.0;
    let fits_down = anchor.bottom() + gap + h <= screen.bottom() - 10.0;
    let fits_up = anchor.top() - gap - h >= screen.top() + 10.0;
    let above = if state.anchor.is_none() {
        false
    } else if state.above {
        fits_up || !fits_down
    } else {
        !fits_down && fits_up
    };
    state.above = above;
    let left = (anchor.center().x - W * 0.5).clamp(
        screen.left() + 12.0,
        (screen.right() - W - 12.0).max(screen.left() + 12.0),
    );
    let top = if above {
        anchor.top() - gap - h
    } else {
        anchor.bottom() + gap
    }
    .clamp(
        screen.top() + 10.0,
        (screen.bottom() - h - 10.0).max(screen.top() + 10.0),
    );
    let panel = Rect::from_min_size(Pos2::new(left.round(), top.round()), Vec2::new(W, h));
    state.popup_rect = panel;
    let ax = anchor.center().x - panel.left();

    let closing = state.closing_at.is_some();
    let (opacity, scaling, dy) = if let Some(t0) = state.closing_at {
        let p = ((now - t0) / 0.16).clamp(0.0, 1.0) as f32;
        (1.0 - p, 1.0 - 0.035 * p, if above { 7.0 } else { -7.0 } * p)
    } else {
        let open_p = ((now - state.opened_at) / 0.24).clamp(0.0, 1.0) as f32;
        let e = cubic_bezier_ease(open_p, EASE_OUT);
        let alpha = ((now - state.opened_at) / 0.18).clamp(0.0, 1.0) as f32;
        (
            alpha,
            0.965 + 0.035 * e,
            if above { 7.0 } else { -7.0 } * (1.0 - e),
        )
    };
    if closing || opacity < 0.999 || (scaling - 1.0).abs() > 1e-4 || dy.abs() > 1e-3 {
        ctx.request_repaint_after(std::time::Duration::from_millis(8));
    }

    let layer_id = egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("markd_inline_code_popup"),
    );
    let tr = egui::emath::TSTransform {
        scaling,
        translation: Vec2::new(
            panel.center().x * (1.0 - scaling),
            panel.center().y * (1.0 - scaling) + dy,
        ),
    };
    if (scaling - 1.0).abs() > 1e-4 || dy.abs() > 1e-3 {
        ctx.set_transform_layer(layer_id, tr);
    } else {
        ctx.set_transform_layer(layer_id, egui::emath::TSTransform::IDENTITY);
    }

    let p_screen = pal(theme);
    if opacity > 0.01 {
        paint_arrow(ctx, layer_id, &p_screen, panel, above, ax);
    }

    let mut clicked_insert = false;
    let mut clicked_close = false;
    let mut hovered_popup = false;

    egui::Area::new(egui::Id::unique("markd_inline_code_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(panel.min)
        .interactable(!closing)
        .show(ctx, |ui| {
            ui.set_opacity(opacity);
            let frame = egui::Frame::new()
                .fill(p_screen.bg)
                .stroke(Stroke::new(1.0, p_screen.line))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::same(0))
                .shadow(egui::Shadow {
                    offset: [0, if p_screen.dark { 16 } else { 18 }],
                    blur: if p_screen.dark { 50 } else { 44 },
                    spread: 0,
                    color: if p_screen.dark {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
                    } else {
                        Color32::from_rgba_unmultiplied(34, 42, 96, 78)
                    },
                });
            frame.show(ui, |ui| {
                let (full, _) = ui.allocate_exact_size(Vec2::new(W, h), egui::Sense::hover());
                let p = ui.painter().clone();
                let ctx = ui.ctx().clone();
                let left = full.left() + PAD_X;
                // 顶部内高光（inset 0 1px 0 rgba(255,255,255,.92)）
                p.line_segment(
                    [
                        Pos2::new(full.left() + 18.0, full.top() + 1.0),
                        Pos2::new(full.right() - 18.0, full.top() + 1.0),
                    ],
                    Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(
                            255,
                            255,
                            255,
                            if p_screen.dark { 22 } else { 180 },
                        ),
                    ),
                );
                hovered_popup = full.contains(
                    ui.input(|i| i.pointer.hover_pos())
                        .unwrap_or(Pos2::new(-9999.0, -9999.0)),
                );

                // ---------- 头部 ----------
                let hy = full.top() + 13.0;
                let ico = Rect::from_min_size(Pos2::new(left, hy), Vec2::splat(30.0));
                let ico_bg0 = mix(
                    p_screen.bg,
                    p_screen.primary,
                    if p_screen.dark { 0.16 } else { 0.14 },
                );
                let ico_bg1 = mix(
                    p_screen.bg,
                    p_screen.primary2,
                    if p_screen.dark { 0.12 } else { 0.10 },
                );
                gradient_btn(&p, ico, 10, ico_bg0, ico_bg1);
                p.rect_stroke(
                    ico,
                    10.0,
                    Stroke::new(1.0, with_a(p_screen.primary, 0.24_f32)),
                    StrokeKind::Inside,
                );
                paint_icon(&p, ico.shrink(7.0), 0, p_screen.primary);
                txt(
                    &p,
                    Pos2::new(ico.right() + 9.0, hy + 9.0),
                    Align2::LEFT_CENTER,
                    "插入行内代码",
                    font(13.0, true),
                    p_screen.ink,
                );
                txt(
                    &p,
                    Pos2::new(ico.right() + 9.0, hy + 23.5),
                    Align2::LEFT_CENTER,
                    "挑一个样式，或自己调一个",
                    font(10.5, true),
                    p_screen.muted,
                );
                let close_rect = Rect::from_min_size(
                    Pos2::new(full.right() - PAD_X - 26.0, hy + 2.0),
                    Vec2::splat(26.0),
                );
                let close_resp = hit(ui, close_rect, "icp_close");
                if close_resp.hovered() {
                    p.rect_filled(close_rect, 8.0, p_screen.pill);
                }
                paint_icon(
                    &p,
                    close_rect.shrink(6.0),
                    1,
                    if close_resp.hovered() {
                        p_screen.ink
                    } else {
                        p_screen.muted
                    },
                );
                if hover_cursor(close_resp).clicked() {
                    clicked_close = true;
                }

                // ---------- 预览条 ----------
                let py = full.top() + 13.0 + 30.0 + 10.0;
                let prev_rect =
                    Rect::from_min_size(Pos2::new(left, py), Vec2::new(CONTENT_W, 40.0));
                let g0 = mix(
                    p_screen.bg,
                    p_screen.primary,
                    if p_screen.dark { 0.07 } else { 0.045 },
                );
                let g1 = mix(
                    p_screen.bg,
                    p_screen.primary2,
                    if p_screen.dark { 0.05 } else { 0.035 },
                );
                gradient_btn(&p, prev_rect, 12, g0, g1);
                p.rect_stroke(
                    prev_rect,
                    12.0,
                    Stroke::new(1.0, p_screen.soft_line),
                    StrokeKind::Inside,
                );
                txt(
                    &p,
                    Pos2::new(prev_rect.left() + 11.0, prev_rect.center().y),
                    Align2::LEFT_CENTER,
                    "预览",
                    font(9.5, true),
                    p_screen.muted,
                );
                let draft = state.draft_style(&prefs_san);
                let before = "正文中";
                let before_w = text_w(&ctx, before, font(11.5, false));
                let mut x = prev_rect.left() + 11.0 + 24.0;
                txt(
                    &p,
                    Pos2::new(x, prev_rect.center().y),
                    Align2::LEFT_CENTER,
                    before,
                    font(11.5, false),
                    p_screen.soft,
                );
                x += before_w + 4.0;
                let chip_size =
                    crate::inline_code::preview_chip_size(&ctx, theme, &draft, PREVIEW_TEXT, 11.0);
                let chip_top = Pos2::new(x + 1.0, prev_rect.center().y - chip_size.y * 0.5);
                let chip_rect = crate::inline_code::paint_preview_chip(
                    &p,
                    chip_top,
                    &ctx,
                    theme,
                    &draft,
                    PREVIEW_TEXT,
                    11.0,
                    1.0,
                );
                x = chip_rect.right() + 3.0;
                if prev_rect.right() - 46.0 > x {
                    txt(
                        &p,
                        Pos2::new(x, prev_rect.center().y),
                        Align2::LEFT_CENTER,
                        "的效果",
                        font(11.5, false),
                        p_screen.soft,
                    );
                }
                let kbd = Rect::from_min_size(
                    Pos2::new(prev_rect.right() - 11.0 - 24.0, prev_rect.center().y - 8.5),
                    Vec2::new(24.0, 17.0),
                );
                p.rect_filled(kbd, 5.0, p_screen.pill);
                p.rect_stroke(
                    kbd,
                    5.0,
                    Stroke::new(1.0, p_screen.pill_line),
                    StrokeKind::Inside,
                );
                txt(
                    &p,
                    kbd.center(),
                    Align2::CENTER_CENTER,
                    "Esc",
                    mono(8.5),
                    p_screen.muted,
                );

                // ---------- 页签 ----------
                let ty = py + 40.0 + 9.0;
                let tabs_rect =
                    Rect::from_min_size(Pos2::new(left, ty), Vec2::new(CONTENT_W, 33.0));
                p.rect_filled(tabs_rect, 11.0, p_screen.pill);
                p.rect_stroke(
                    tabs_rect,
                    11.0,
                    Stroke::new(1.0, p_screen.pill_line),
                    StrokeKind::Inside,
                );
                let tab_w = (CONTENT_W - 8.0) / 2.0;
                for (i, (tab, label, icon)) in [
                    (IcTab::Presets, "预设样式", 2u8),
                    (IcTab::Custom, "自定义", 3u8),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = Rect::from_min_size(
                        Pos2::new(
                            tabs_rect.left() + 3.0 + i as f32 * (tab_w + 2.0),
                            tabs_rect.top() + 3.0,
                        ),
                        Vec2::new(tab_w, 27.0),
                    );
                    let resp = hit(ui, r, ("icp_tab", i));
                    let on = state.tab == tab;
                    if on {
                        p.rect_filled(r, 8.0, p_screen.tabon);
                        p.rect_stroke(
                            r,
                            8.0,
                            Stroke::new(1.0, with_a(p_screen.primary, 0.18_f32)),
                            StrokeKind::Inside,
                        );
                    }
                    let color = if on {
                        p_screen.primary
                    } else if resp.hovered() {
                        p_screen.ink
                    } else {
                        p_screen.soft
                    };
                    let lw = text_w(&ctx, label, font(11.5, true));
                    let icon_w = 12.0;
                    let total = icon_w + 5.0 + lw;
                    let sx = r.center().x - total * 0.5;
                    paint_icon(
                        &p,
                        Rect::from_min_size(Pos2::new(sx, r.center().y - 6.0), Vec2::splat(12.0)),
                        icon,
                        color,
                    );
                    txt(
                        &p,
                        Pos2::new(sx + icon_w + 5.0, r.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        font(11.5, true),
                        color,
                    );
                    if hover_cursor(resp).clicked() {
                        state.set_tab(tab, &prefs_san);
                    }
                }

                // ---------- 主体 ----------
                let body_top = tabs_rect.bottom() + 9.0;
                if state.tab == IcTab::Presets {
                    let mut grid_top = body_top;
                    if let Some(saved) = prefs_san.custom.as_ref() {
                        let mine_rect = Rect::from_min_size(
                            Pos2::new(left, body_top),
                            Vec2::new(CONTENT_W, 42.0),
                        );
                        let resp = hit(ui, mine_rect, "icp_mine");
                        let on = state.preset == "mine";
                        let hovered = resp.hovered();
                        let bg = if on {
                            mix(
                                p_screen.bg,
                                p_screen.primary,
                                if p_screen.dark { 0.16 } else { 0.09 },
                            )
                        } else if hovered {
                            mix(
                                p_screen.bg,
                                p_screen.primary,
                                if p_screen.dark { 0.10 } else { 0.07 },
                            )
                        } else {
                            mix(
                                p_screen.bg,
                                p_screen.primary,
                                if p_screen.dark { 0.06 } else { 0.04 },
                            )
                        };
                        let r = mine_rect
                            .translate(Vec2::new(0.0, if hovered && !on { -1.0 } else { 0.0 }));
                        p.rect_filled(r, 11.0, bg);
                        let border = if on {
                            with_a(p_screen.primary, 0.50_f32)
                        } else if hovered {
                            with_a(p_screen.primary, 0.48_f32)
                        } else {
                            with_a(p_screen.primary, 0.32_f32)
                        };
                        p.rect_stroke(r, 11.0, Stroke::new(1.0, border), StrokeKind::Inside);
                        // 星标图标
                        let star_bg = Rect::from_min_size(
                            Pos2::new(r.left() + 9.0, r.center().y - 12.0),
                            Vec2::splat(24.0),
                        );
                        gradient_btn(
                            &p,
                            star_bg,
                            8,
                            Color32::from_rgb(0xfb, 0xbf, 0x24),
                            Color32::from_rgb(0xf5, 0x9e, 0x0b),
                        );
                        p.add(Shape::convex_polygon(
                            star_points(star_bg.center(), 6.4, 2.8),
                            Color32::WHITE,
                            Stroke::NONE,
                        ));
                        txt(
                            &p,
                            Pos2::new(star_bg.right() + 8.0, r.center().y - 6.0),
                            Align2::LEFT_CENTER,
                            "我的样式",
                            font(11.5, true),
                            p_screen.ink,
                        );
                        txt(
                            &p,
                            Pos2::new(star_bg.right() + 8.0, r.center().y + 7.5),
                            Align2::LEFT_CENTER,
                            "自定义保存 · 一键复用",
                            font(9.5, true),
                            p_screen.muted,
                        );
                        // 右侧样例芯片 + 选中对勾
                        let sample_style = InlineCodeStyle::Custom(saved.clone().sanitized());
                        let sample_size = crate::inline_code::preview_chip_size(
                            &ctx,
                            theme,
                            &sample_style,
                            SAMPLE_TEXT,
                            10.5,
                        );
                        let sample_right = r.right() - if on { 30.0 } else { 11.0 };
                        let sample_left =
                            (sample_right - sample_size.x).max(star_bg.right() + 96.0);
                        crate::inline_code::paint_preview_chip(
                            &p,
                            Pos2::new(sample_left, r.center().y - sample_size.y * 0.5),
                            &ctx,
                            theme,
                            &sample_style,
                            SAMPLE_TEXT,
                            10.5,
                            1.0,
                        );
                        if on {
                            let cc = Pos2::new(r.right() - 19.0, r.center().y);
                            p.circle_filled(cc, 8.0, p_screen.primary);
                            txt(
                                &p,
                                cc,
                                Align2::CENTER_CENTER,
                                "✓",
                                font(9.5, true),
                                Color32::WHITE,
                            );
                        }
                        if hover_cursor(resp).clicked() {
                            state.tab = IcTab::Presets;
                            state.preset = "mine".into();
                        }
                        grid_top = mine_rect.bottom() + 7.0;
                    }
                    // 3 列 × 2 行预设卡片
                    let gap = 7.0;
                    let cw = (CONTENT_W - gap * 2.0) / 3.0;
                    let ch = 65.0;
                    for (i, preset) in InlineCodePreset::ALL.iter().enumerate() {
                        let col = i % 3;
                        let row = i / 3;
                        let r = Rect::from_min_size(
                            Pos2::new(
                                left + col as f32 * (cw + gap),
                                grid_top + row as f32 * (ch + gap),
                            ),
                            Vec2::new(cw, ch),
                        );
                        let resp = hit(ui, r, ("icp_card", i));
                        let on = state.preset == preset.id();
                        let hovered = resp.hovered();
                        let rr =
                            r.translate(Vec2::new(0.0, if hovered && !on { -1.0 } else { 0.0 }));
                        let fill = if on {
                            mix(
                                p_screen.bg,
                                p_screen.primary,
                                if p_screen.dark { 0.15 } else { 0.08 },
                            )
                        } else if hovered {
                            p_screen.card_hover
                        } else {
                            p_screen.card
                        };
                        p.rect_filled(rr, 11.0, fill);
                        let border = if on {
                            with_a(p_screen.primary, 0.48_f32)
                        } else if hovered {
                            with_a(p_screen.primary, 0.28_f32)
                        } else {
                            p_screen.soft_line
                        };
                        p.rect_stroke(rr, 11.0, Stroke::new(1.0, border), StrokeKind::Inside);
                        let sample_style = InlineCodeStyle::Preset(*preset);
                        let sample_size = crate::inline_code::preview_chip_size(
                            &ctx,
                            theme,
                            &sample_style,
                            SAMPLE_TEXT,
                            11.0,
                        );
                        crate::inline_code::paint_preview_chip(
                            &p,
                            Pos2::new(
                                (rr.center().x - sample_size.x * 0.5).max(rr.left() + 4.0),
                                rr.top() + 15.0 - sample_size.y * 0.5 + 8.0,
                            ),
                            &ctx,
                            theme,
                            &sample_style,
                            SAMPLE_TEXT,
                            11.0,
                            1.0,
                        );
                        txt(
                            &p,
                            Pos2::new(rr.center().x, rr.bottom() - 16.0),
                            Align2::CENTER_CENTER,
                            preset.name(),
                            font(10.5, true),
                            if on { p_screen.primary } else { p_screen.soft },
                        );
                        if on {
                            let cc = Pos2::new(rr.right() - 12.0, rr.top() + 12.0);
                            p.circle_filled(cc, 7.0, p_screen.primary);
                            txt(
                                &p,
                                cc,
                                Align2::CENTER_CENTER,
                                "✓",
                                font(8.5, true),
                                Color32::WHITE,
                            );
                        }
                        if hover_cursor(resp).clicked() {
                            state.tab = IcTab::Presets;
                            state.preset = preset.id().into();
                        }
                    }
                } else {
                    // 自定义页：5 行（间隔 7，行高 29）
                    let mut c = state.current_custom(&prefs_san);
                    let mut changed = false;
                    let _ = &mut changed;
                    let step = 29.0 + 7.0;
                    let (y0, x0) =
                        custom_row(full, &p, &p_screen, body_top - full.top(), "文字颜色");
                    if let Some(new_fg) = swatch_row(
                        ui,
                        &p,
                        &p_screen,
                        theme,
                        y0,
                        x0,
                        &TEXT_COLORS,
                        &c.fg,
                        false,
                        "icp_fg",
                    ) {
                        c.fg = new_fg;
                    }
                    let (y1, x1) = custom_row(
                        full,
                        &p,
                        &p_screen,
                        body_top - full.top() + step,
                        "背景颜色",
                    );
                    if let Some(new_bg) = swatch_row(
                        ui, &p, &p_screen, theme, y1, x1, &BG_COLORS, &c.bg, true, "icp_bg",
                    ) {
                        c.bg = new_bg;
                    }
                    // 右侧 hex 徽章
                    let fg_hex = normalize_hex(&c.fg)
                        .unwrap_or_else(|| "#db2777".into())
                        .to_uppercase();
                    let fg_badge = Rect::from_min_size(
                        Pos2::new(left + CONTENT_W - 50.0, y0 + 8.0),
                        Vec2::new(50.0, 17.0),
                    );
                    p.rect_filled(fg_badge, 5.0, p_screen.pill);
                    p.rect_stroke(
                        fg_badge,
                        5.0,
                        Stroke::new(1.0, p_screen.pill_line),
                        StrokeKind::Inside,
                    );
                    txt(
                        &p,
                        fg_badge.center(),
                        Align2::CENTER_CENTER,
                        &fg_hex,
                        mono(8.8),
                        p_screen.muted,
                    );
                    let bg_txt = if c.bg.eq_ignore_ascii_case("transparent") {
                        "透明".to_string()
                    } else {
                        normalize_hex(&c.bg)
                            .unwrap_or_else(|| "#EEF2FF".into())
                            .to_uppercase()
                    };
                    let bg_badge = Rect::from_min_size(
                        Pos2::new(left + CONTENT_W - 50.0, y1 + 8.0),
                        Vec2::new(50.0, 17.0),
                    );
                    p.rect_filled(bg_badge, 5.0, p_screen.pill);
                    p.rect_stroke(
                        bg_badge,
                        5.0,
                        Stroke::new(1.0, p_screen.pill_line),
                        StrokeKind::Inside,
                    );
                    txt(
                        &p,
                        bg_badge.center(),
                        Align2::CENTER_CENTER,
                        &bg_txt,
                        mono(8.8),
                        p_screen.muted,
                    );

                    let (y2, x2) = custom_row(
                        full,
                        &p,
                        &p_screen,
                        body_top - full.top() + step * 2.0,
                        "边框",
                    );
                    let bd_items: Vec<(String, bool)> = BORDER_OPTS
                        .iter()
                        .map(|b| (b.name().to_string(), c.border == *b))
                        .collect();
                    if let Some(i) = seg_row(ui, &p, &p_screen, y2, x2, &bd_items, "icp_bd") {
                        c.border = BORDER_OPTS[i];
                    }
                    let (y3, x3) = custom_row(
                        full,
                        &p,
                        &p_screen,
                        body_top - full.top() + step * 3.0,
                        "圆角",
                    );
                    let r_items: Vec<(String, bool)> = RADIUS_OPTS
                        .iter()
                        .map(|(v, n)| (n.to_string(), c.radius == *v))
                        .collect();
                    if let Some(i) = seg_row(ui, &p, &p_screen, y3, x3, &r_items, "icp_r") {
                        c.radius = RADIUS_OPTS[i].0;
                    }
                    let (y4, x4) = custom_row(
                        full,
                        &p,
                        &p_screen,
                        body_top - full.top() + step * 4.0,
                        "字重",
                    );
                    let w_items: Vec<(String, bool)> = WEIGHT_OPTS
                        .iter()
                        .map(|(v, n)| (n.to_string(), c.bold == *v))
                        .collect();
                    if let Some(i) = seg_row(ui, &p, &p_screen, y4, x4, &w_items, "icp_bold") {
                        c.bold = WEIGHT_OPTS[i].0;
                    }
                    state.custom = Some(c.sanitized());
                }

                // ---------- 底栏 ----------
                let foot_top = full.bottom() - 12.0 - 30.0 - 10.0 - 1.0;
                p.line_segment(
                    [
                        Pos2::new(left, foot_top),
                        Pos2::new(left + CONTENT_W, foot_top),
                    ],
                    Stroke::new(1.0, p_screen.soft_line),
                );
                let btn_y = foot_top + 11.0;
                let btn_h = 30.0;
                let tip = if state.tab == IcTab::Custom {
                    "插入后自动保存为「我的样式」，下次可一键复用"
                } else {
                    "选好后点击插入 · 会自动记住上次样式"
                };
                let cancel_w = 50.0;
                let apply_w = 78.0;
                let tip_right = left + CONTENT_W - cancel_w - apply_w - 14.0;
                txt(
                    &p,
                    Pos2::new(left, btn_y + btn_h * 0.5),
                    Align2::LEFT_CENTER,
                    tip,
                    font(9.5, true),
                    p_screen.muted,
                );
                let _ = tip_right;
                let cancel_rect = Rect::from_min_size(
                    Pos2::new(left + CONTENT_W - apply_w - 7.0 - cancel_w, btn_y),
                    Vec2::new(cancel_w, btn_h),
                );
                let cancel_resp = hit(ui, cancel_rect, "icp_cancel");
                p.rect_filled(
                    cancel_rect,
                    9.0,
                    if cancel_resp.hovered() {
                        p_screen.pill
                    } else {
                        Color32::TRANSPARENT
                    },
                );
                p.rect_stroke(
                    cancel_rect,
                    9.0,
                    Stroke::new(1.0, p_screen.soft_line),
                    StrokeKind::Inside,
                );
                txt(
                    &p,
                    cancel_rect.center(),
                    Align2::CENTER_CENTER,
                    "取消",
                    font(11.5, true),
                    if cancel_resp.hovered() {
                        p_screen.ink
                    } else {
                        p_screen.soft
                    },
                );
                if hover_cursor(cancel_resp).clicked() {
                    clicked_close = true;
                }
                let apply_rect = Rect::from_min_size(
                    Pos2::new(left + CONTENT_W - apply_w, btn_y),
                    Vec2::new(apply_w, btn_h),
                );
                let apply_resp = hit(ui, apply_rect, "icp_apply");
                let ar = apply_rect.translate(Vec2::new(
                    0.0,
                    if apply_resp.hovered() { -1.0 } else { 0.0 },
                ));
                gradient_btn(&p, ar, 9, p_screen.primary, p_screen.primary2);
                if apply_resp.hovered() {
                    p.rect_filled(ar, 9.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
                }
                txt(
                    &p,
                    ar.center(),
                    Align2::CENTER_CENTER,
                    "插入代码",
                    font(11.5, true),
                    Color32::WHITE,
                );
                if hover_cursor(apply_resp).clicked() {
                    clicked_insert = true;
                }
            });
        });

    if closing {
        return outcome;
    }

    // ---------- 键盘：Esc / Enter / 方向键（预设网格循环） ----------
    let just_opened = now - state.opened_at < 0.08;
    if clicked_close {
        state.close(now);
        outcome.close = true;
        return outcome;
    }
    let pending_enter = std::mem::take(&mut state.pending_enter);
    let pending_escape = std::mem::take(&mut state.pending_escape);
    let mut pending_step = std::mem::take(&mut state.pending_step);
    let esc = pending_escape
        || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if esc {
        state.close(now);
        outcome.close = true;
        return outcome;
    }
    if state.tab == IcTab::Presets {
        let mut step = pending_step;
        pending_step = 0;
        if step == 0 {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft))
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp))
            {
                step = -1;
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight))
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown))
            {
                step = 1;
            }
        }
        if step != 0 {
            let mut ids: Vec<String> = Vec::with_capacity(7);
            if has_mine {
                ids.push("mine".into());
            }
            for p in InlineCodePreset::ALL {
                ids.push(p.id().into());
            }
            let cur = ids.iter().position(|id| *id == state.preset).unwrap_or(0) as i32;
            let next = ((cur + step + ids.len() as i32) % ids.len() as i32) as usize;
            state.preset = ids[next].clone();
            ctx.request_repaint();
        }
    }
    let enter =
        pending_enter || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let _ = pending_step;
    if enter || clicked_insert {
        clicked_insert = true;
    }

    // 点击外部 / 滚轮关闭（打开首帧不判，避免生成弹窗的那次点击立刻把弹窗关掉）。
    let press = ctx
        .input(|i| i.pointer.any_pressed())
        .then(|| ctx.input(|i| i.pointer.press_origin()))
        .flatten();
    if !just_opened && let Some(pos) = press {
        if !state.popup_rect.expand(4.0).contains(pos) {
            // 取色器弹出的子面板也算弹窗内部，不因选色点击被关掉。
            let in_any_popup = ctx
                .layer_id_at(pos)
                .is_some_and(|l| l.order == egui::Order::Foreground);
            if !in_any_popup {
                state.close(now);
                outcome.close = true;
                return outcome;
            }
        }
    }
    if !just_opened && !hovered_popup {
        let scrolled = ctx.input(|i| i.smooth_scroll_delta.y.abs() > 0.5);
        if scrolled {
            state.close(now);
            outcome.close = true;
            return outcome;
        }
    }

    if clicked_insert {
        let from_custom = state.tab == IcTab::Custom;
        let style = match state.current_draft(&prefs_san) {
            Pick::Custom => {
                let c = state
                    .custom
                    .clone()
                    .unwrap_or_else(|| state.current_custom(&prefs_san))
                    .sanitized();
                prefs.custom = Some(c.clone());
                prefs.last = "__custom__".into();
                InlineCodeStyle::Custom(c)
            }
            Pick::Mine => {
                let c = prefs.custom.clone().unwrap_or_default().sanitized();
                prefs.last = "mine".into();
                InlineCodeStyle::Custom(c)
            }
            Pick::Preset(p) => {
                prefs.last = p.id().into();
                InlineCodeStyle::Preset(p)
            }
        };
        prefs.sanitized_in_place();
        outcome.preset_name = match &style {
            InlineCodeStyle::Custom(_) if from_custom => "我的样式".into(),
            InlineCodeStyle::Custom(_) => "我的样式".into(),
            InlineCodeStyle::Preset(p) => p.name().into(),
            InlineCodeStyle::Legacy => "默认".into(),
        };
        outcome.from_custom = from_custom;
        outcome.style = Some(style);
        state.close(now);
        outcome.close = true;
    }
    outcome
}

trait PrefsSanitizeInPlace {
    fn sanitized_in_place(&mut self);
}

impl PrefsSanitizeInPlace for InlineCodePrefs {
    fn sanitized_in_place(&mut self) {
        let s = self.clone().sanitized();
        *self = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved_custom() -> InlineCodeCustom {
        InlineCodeCustom {
            fg: "#059669".into(),
            bg: "#fff7ed".into(),
            border: InlineCodeBorder::Dashed,
            radius: 12,
            bold: true,
        }
    }

    #[test]
    fn open_restores_last_custom_tab_and_draft() {
        let prefs = InlineCodePrefs {
            last: "__custom__".into(),
            custom: Some(saved_custom()),
            ..Default::default()
        };
        let mut st = InlineCodePopupState::default();
        st.open(&prefs, None, 3.0);
        assert!(st.is_active());
        assert_eq!(st.tab, IcTab::Custom);
        assert_eq!(st.custom, Some(saved_custom().sanitized()));
        assert_eq!(
            st.draft_style(&prefs),
            InlineCodeStyle::Custom(saved_custom().sanitized())
        );
        assert_eq!(st.current_draft(&prefs), Pick::Custom);
    }

    #[test]
    fn open_restores_mine_and_preset_choices() {
        let mut prefs = InlineCodePrefs {
            last: "mine".into(),
            custom: Some(saved_custom()),
            ..Default::default()
        };
        let mut st = InlineCodePopupState::default();
        st.open(&prefs, None, 1.0);
        assert_eq!(st.tab, IcTab::Presets);
        assert_eq!(st.preset, "mine");
        assert_eq!(st.current_draft(&prefs), Pick::Mine);
        assert_eq!(
            st.draft_style(&prefs),
            InlineCodeStyle::Custom(saved_custom().sanitized())
        );

        // 没有「我的样式」时回退到默认预设。
        prefs.custom = None;
        let mut st = InlineCodePopupState::default();
        st.open(&prefs, None, 1.0);
        assert_eq!(st.preset, "default");
        assert_eq!(
            st.current_draft(&prefs),
            Pick::Preset(InlineCodePreset::Default)
        );

        let prefs = InlineCodePrefs {
            last: "pill".into(),
            custom: None,
            ..Default::default()
        };
        let mut st = InlineCodePopupState::default();
        st.open(&prefs, None, 1.0);
        assert_eq!(st.preset, "pill");
        assert_eq!(
            st.current_draft(&prefs),
            Pick::Preset(InlineCodePreset::Pill)
        );
    }

    #[test]
    fn close_keeps_state_for_exit_animation_then_close_now_resets() {
        let mut st = InlineCodePopupState::default();
        st.open(&InlineCodePrefs::default(), None, 0.0);
        st.closing_at = None;
        st.close(1.0);
        assert!(st.is_active(), "关闭动画期间仍需继续绘制");
        assert_eq!(st.closing_at, Some(1.0));
        // 重复 close 不重置动画起点。
        st.close(2.0);
        assert_eq!(st.closing_at, Some(1.0));
        st.close_now();
        assert!(!st.is_active());
        assert!(st.closing_at.is_none());
    }
}
