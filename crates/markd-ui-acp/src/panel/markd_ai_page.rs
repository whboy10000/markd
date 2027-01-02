//! MarkdAI 标签页的 WorkBuddy 风格整页。
//!
//! 视觉对照原型 `WorkBuddy · 界面还原`（`/Users/whboy/WorkBuddy/2027-01-01-11-19-14/index.html`）：
//! - 左侧会话栏 268px（#f6f6f6，右边 1px #e8e8e8）：品牌 / 工具行 → 主导航（新建任务、
//!   专家·技能·连接器、定时任务、资料库、发现）→ 「最近」会话列表（含搜索与悬停删除）；
//! - 右侧主区白底：顶部标题栏（会话标题 + 模型配置 / 搜索 / 分享 / 侧栏开关）→ 聊天滚动区
//!   （用户消息右对齐气泡 #f0f0f3，圆角 15/15/4/15，新消息上浮淡入）→ 底部圆角输入卡
//!   （最大宽 820 居中，#fafafa，圆角 14）：多行输入 + 按钮行（圆形 ＋、插件▾、技能▾、
//!   思考研究、联网搜索、完全访问▾ ｜ 模型▾、标准▾、麦克风、黑色圆形发送）+ 脚注；
//! - 深色主题按同一套层级派生深色调色板。
//!
//! 真实的 ACP 会话、流式时间线、思考过程 / 工具卡片、写入编辑器、权限确认、
//! 流式写入进度、模型选择弹层都沿用 `panel.rs` 的实现，只替换页面外观。

#![allow(deprecated)]

use super::*;
use egui::{
    Align2, CornerRadius, FontId, Layout, Margin, Order, Pos2, Rect, Sense, Stroke, StrokeKind,
    UiBuilder, pos2, vec2,
};

const WB_PAGE_STATE_ID: &str = "markd_ai_wb_page_state";

// ---------------------------------------------------------------------------
// 调色板（浅色逐项取自原型 CSS；深色按同一层级派生）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct WbPal {
    sidebar_bg: Color32,
    sidebar_border: Color32,
    main_bg: Color32,
    text: Color32,
    text_sub: Color32,
    text_mute: Color32,
    hover: Color32,
    active: Color32,
    danger: Color32,
    accent: Color32,
    icon_color: Color32,
    icon_hover: Color32,
    nav_text: Color32,
    nav_icon: Color32,
    rec_text: Color32,
    rec_icon: Color32,
    rec_time: Color32,
    section_label: Color32,
    composer_bg: Color32,
    composer_bg_focus: Color32,
    composer_border: Color32,
    composer_border_focus: Color32,
    textarea_text: Color32,
    placeholder: Color32,
    text_btn_text: Color32,
    text_btn_hover: Color32,
    round_add_border: Color32,
    round_add_hover_border: Color32,
    round_add_icon: Color32,
    research_bg: Color32,
    research_fg: Color32,
    research_hover: Color32,
    search_bg: Color32,
    search_fg: Color32,
    search_hover: Color32,
    send_bg: Color32,
    send_bg_hover: Color32,
    send_fg: Color32,
    bubble_bg: Color32,
    bubble_border: Color32,
    bubble_text: Color32,
    menu_bg: Color32,
    menu_border: Color32,
    menu_hover: Color32,
    menu_text: Color32,
    footnote: Color32,
    toast_bg: Color32,
    toast_fg: Color32,
    input_bg: Color32,
    input_border: Color32,
    input_border_focus: Color32,
    shadow: Color32,
    logo_bg: Color32,
}

impl WbPal {
    fn new(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                sidebar_bg: Color32::from_rgb(37, 37, 40),
                sidebar_border: Color32::from_rgb(56, 56, 62),
                main_bg: Color32::from_rgb(30, 30, 32),
                text: Color32::from_rgb(232, 232, 235),
                text_sub: Color32::from_rgb(150, 150, 158),
                text_mute: Color32::from_rgb(118, 118, 126),
                hover: Color32::from_rgb(49, 49, 54),
                active: Color32::from_rgb(58, 58, 64),
                danger: Color32::from_rgb(240, 110, 110),
                accent: Color32::from_rgb(167, 139, 250),
                icon_color: Color32::from_rgb(162, 162, 170),
                icon_hover: Color32::from_rgb(235, 235, 238),
                nav_text: Color32::from_rgb(228, 228, 232),
                nav_icon: Color32::from_rgb(200, 200, 206),
                rec_text: Color32::from_rgb(214, 214, 218),
                rec_icon: Color32::from_rgb(150, 150, 158),
                rec_time: Color32::from_rgb(122, 122, 130),
                section_label: Color32::from_rgb(136, 136, 144),
                composer_bg: Color32::from_rgb(38, 38, 41),
                composer_bg_focus: Color32::from_rgb(43, 43, 47),
                composer_border: Color32::from_rgb(60, 60, 66),
                composer_border_focus: Color32::from_rgb(96, 96, 106),
                textarea_text: Color32::from_rgb(232, 232, 235),
                placeholder: Color32::from_rgb(126, 126, 134),
                text_btn_text: Color32::from_rgb(202, 202, 208),
                text_btn_hover: Color32::from_rgb(53, 53, 58),
                round_add_border: Color32::from_rgb(78, 78, 86),
                round_add_hover_border: Color32::from_rgb(104, 104, 114),
                round_add_icon: Color32::from_rgb(198, 198, 206),
                research_bg: Color32::from_rgb(52, 44, 86),
                research_fg: Color32::from_rgb(186, 170, 255),
                research_hover: Color32::from_rgb(61, 51, 100),
                search_bg: Color32::from_rgb(34, 51, 79),
                search_fg: Color32::from_rgb(138, 180, 255),
                search_hover: Color32::from_rgb(43, 63, 96),
                send_bg: Color32::from_rgb(242, 242, 245),
                send_bg_hover: Color32::from_rgb(255, 255, 255),
                send_fg: Color32::from_rgb(20, 20, 22),
                bubble_bg: Color32::from_rgb(46, 46, 52),
                bubble_border: Color32::from_rgb(58, 58, 65),
                bubble_text: Color32::from_rgb(236, 236, 238),
                menu_bg: Color32::from_rgb(42, 42, 46),
                menu_border: Color32::from_rgb(64, 64, 70),
                menu_hover: Color32::from_rgb(54, 54, 60),
                menu_text: Color32::from_rgb(222, 222, 226),
                footnote: Color32::from_rgb(112, 112, 120),
                toast_bg: Color32::from_rgba_unmultiplied(240, 240, 244, 235),
                toast_fg: Color32::from_rgb(28, 28, 32),
                input_bg: Color32::from_rgb(45, 45, 49),
                input_border: Color32::from_rgb(72, 72, 79),
                input_border_focus: Color32::from_rgb(122, 122, 132),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 70),
                logo_bg: Color32::from_rgb(99, 102, 241),
            }
        } else {
            Self {
                sidebar_bg: Color32::from_rgb(246, 246, 246),
                sidebar_border: Color32::from_rgb(232, 232, 232),
                main_bg: Color32::from_rgb(255, 255, 255),
                text: Color32::from_rgb(29, 29, 31),
                text_sub: Color32::from_rgb(138, 138, 142),
                text_mute: Color32::from_rgb(167, 167, 173),
                hover: Color32::from_rgb(235, 235, 237),
                active: Color32::from_rgb(231, 231, 233),
                danger: Color32::from_rgb(227, 75, 75),
                accent: Color32::from_rgb(124, 92, 255),
                icon_color: Color32::from_rgb(102, 102, 107),
                icon_hover: Color32::from_rgb(29, 29, 31),
                nav_text: Color32::from_rgb(36, 36, 40),
                nav_icon: Color32::from_rgb(51, 51, 56),
                rec_text: Color32::from_rgb(42, 42, 46),
                rec_icon: Color32::from_rgb(85, 85, 91),
                rec_time: Color32::from_rgb(160, 160, 166),
                section_label: Color32::from_rgb(155, 155, 161),
                composer_bg: Color32::from_rgb(250, 250, 250),
                composer_bg_focus: Color32::from_rgb(255, 255, 255),
                composer_border: Color32::from_rgb(228, 228, 231),
                composer_border_focus: Color32::from_rgb(207, 207, 214),
                textarea_text: Color32::from_rgb(36, 36, 40),
                placeholder: Color32::from_rgb(163, 163, 169),
                text_btn_text: Color32::from_rgb(74, 74, 80),
                text_btn_hover: Color32::from_rgb(237, 237, 240),
                round_add_border: Color32::from_rgb(216, 216, 222),
                round_add_hover_border: Color32::from_rgb(196, 196, 204),
                round_add_icon: Color32::from_rgb(85, 85, 91),
                research_bg: Color32::from_rgb(238, 235, 255),
                research_fg: Color32::from_rgb(91, 67, 232),
                research_hover: Color32::from_rgb(229, 224, 255),
                search_bg: Color32::from_rgb(232, 242, 255),
                search_fg: Color32::from_rgb(37, 99, 235),
                search_hover: Color32::from_rgb(219, 234, 255),
                send_bg: Color32::from_rgb(13, 13, 15),
                send_bg_hover: Color32::from_rgb(44, 44, 49),
                send_fg: Color32::WHITE,
                bubble_bg: Color32::from_rgb(240, 240, 243),
                bubble_border: Color32::from_rgb(233, 233, 237),
                bubble_text: Color32::from_rgb(34, 34, 39),
                menu_bg: Color32::WHITE,
                menu_border: Color32::from_rgb(229, 229, 232),
                menu_hover: Color32::from_rgb(243, 243, 245),
                menu_text: Color32::from_rgb(51, 51, 51),
                footnote: Color32::from_rgb(185, 185, 191),
                toast_bg: Color32::from_rgba_unmultiplied(28, 28, 32, 235),
                toast_fg: Color32::WHITE,
                input_bg: Color32::WHITE,
                input_border: Color32::from_rgb(222, 222, 226),
                input_border_focus: Color32::from_rgb(183, 183, 192),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 16),
                logo_bg: Color32::from_rgb(79, 70, 229),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 线性图标（24×24 viewBox，对照原型 SVG sprite）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum WbIcon {
    Sidebar,
    Search,
    Filter,
    PlusCircle,
    Expert,
    Clock,
    Chat,
    Close,
    Plus,
    Skill,
    Research,
    Globe,
    Chevron,
    Mic,
    SendArrow,
    Share,
    Stop,
}

fn paint_wb_icon(painter: &egui::Painter, rect: Rect, icon: WbIcon, color: Color32, stroke_w: f32) {
    let s = rect.width().min(rect.height());
    if s <= 0.0 {
        return;
    }
    let k = s / 24.0;
    let ox = rect.center().x - s * 0.5;
    let oy = rect.center().y - s * 0.5;
    let p = |x: f32, y: f32| pos2(ox + x * k, oy + y * k);
    let sw = stroke_w * k;
    let line = |pts: &[Pos2]| {
        painter.add(egui::Shape::line(pts.to_vec(), Stroke::new(sw, color)));
    };
    let polygon = |pts: &[Pos2]| {
        painter.add(egui::Shape::convex_polygon(
            pts.to_vec(),
            color,
            Stroke::NONE,
        ));
    };
    match icon {
        WbIcon::Sidebar => {
            let r = Rect::from_min_max(p(3.0, 4.0), p(21.0, 20.0));
            painter.rect_stroke(
                r,
                CornerRadius::same((2.5 * k).round().max(1.0) as u8),
                Stroke::new(sw, color),
                StrokeKind::Inside,
            );
            line(&[p(9.0, 4.0), p(9.0, 20.0)]);
        }
        WbIcon::Search => {
            painter.circle_stroke(p(10.8, 10.8), 6.3 * k, Stroke::new(sw, color));
            line(&[p(15.5, 15.5), p(20.0, 20.0)]);
        }
        WbIcon::Filter => {
            line(&[
                p(4.0, 5.0),
                p(20.0, 5.0),
                p(13.8, 12.4),
                p(13.8, 19.0),
                p(10.2, 20.6),
                p(10.2, 12.4),
                p(4.0, 5.0),
            ]);
        }
        WbIcon::PlusCircle => {
            painter.circle_stroke(p(12.0, 12.0), 8.7 * k, Stroke::new(sw, color));
            line(&[p(12.0, 8.4), p(12.0, 15.6)]);
            line(&[p(8.4, 12.0), p(15.6, 12.0)]);
        }
        WbIcon::Expert => {
            line(&[
                p(12.0, 3.0),
                p(20.0, 7.5),
                p(20.0, 16.5),
                p(12.0, 21.0),
                p(4.0, 16.5),
                p(4.0, 7.5),
                p(12.0, 3.0),
            ]);
            painter.circle_stroke(p(12.0, 11.0), 2.1 * k, Stroke::new(sw, color));
            line(&[
                p(8.3, 16.4),
                p(9.4, 14.7),
                p(12.0, 13.9),
                p(14.6, 14.7),
                p(15.7, 16.4),
            ]);
        }
        WbIcon::Clock => {
            painter.circle_stroke(p(12.0, 12.0), 8.6 * k, Stroke::new(sw, color));
            line(&[p(12.0, 7.3), p(12.0, 12.0), p(15.2, 14.0)]);
        }
        WbIcon::Chat => {
            line(&[
                p(20.0, 11.5),
                p(19.5, 14.1),
                p(18.0, 16.3),
                p(15.6, 17.9),
                p(12.6, 18.7),
                p(9.4, 18.5),
                p(6.8, 17.4),
                p(4.0, 20.0),
                p(5.2, 16.4),
                p(4.4, 14.2),
                p(4.0, 11.5),
                p(4.5, 8.8),
                p(5.9, 6.6),
                p(8.2, 5.0),
                p(11.2, 4.3),
                p(14.3, 4.5),
                p(17.0, 5.7),
                p(19.0, 7.8),
                p(20.0, 11.5),
            ]);
        }
        WbIcon::Close => {
            line(&[p(6.5, 6.5), p(17.5, 17.5)]);
            line(&[p(17.5, 6.5), p(6.5, 17.5)]);
        }
        WbIcon::Plus => {
            line(&[p(12.0, 5.0), p(12.0, 19.0)]);
            line(&[p(5.0, 12.0), p(19.0, 12.0)]);
        }
        WbIcon::Skill => {
            line(&[
                p(11.0, 3.0),
                p(12.5, 7.2),
                p(16.7, 8.7),
                p(12.5, 10.2),
                p(11.0, 14.4),
                p(9.5, 10.2),
                p(5.3, 8.7),
                p(9.5, 7.2),
                p(11.0, 3.0),
            ]);
            line(&[p(18.0, 14.0), p(18.0, 20.0)]);
            line(&[p(15.0, 17.0), p(21.0, 17.0)]);
        }
        WbIcon::Research => {
            painter.circle_stroke(p(12.0, 12.0), 2.3 * k, Stroke::new(sw, color));
            for (x, y) in [
                (12.0, 4.8),
                (18.2, 8.4),
                (18.2, 15.6),
                (12.0, 19.2),
                (5.8, 15.6),
                (5.8, 8.4),
            ] {
                painter.circle_stroke(p(x, y), 1.7 * k, Stroke::new(sw, color));
            }
        }
        WbIcon::Globe => {
            painter.circle_stroke(p(12.0, 12.0), 8.5 * k, Stroke::new(sw, color));
            line(&[p(3.5, 12.0), p(20.5, 12.0)]);
            let mut right = Vec::new();
            let mut left = Vec::new();
            for i in 0..=12 {
                let t = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 12.0;
                let dx = 3.7 * t.cos();
                let y = 12.0 + 8.5 * t.sin();
                right.push(p(12.0 + dx, y));
                left.push(p(12.0 - dx, y));
            }
            line(&right);
            line(&left);
        }
        WbIcon::Chevron => {
            line(&[p(6.5, 9.5), p(12.0, 15.0), p(17.5, 9.5)]);
        }
        WbIcon::Mic => {
            let r = Rect::from_min_max(p(9.0, 3.5), p(15.0, 14.5));
            painter.rect_stroke(
                r,
                CornerRadius::same((3.0 * k).round().max(1.0) as u8),
                Stroke::new(sw, color),
                StrokeKind::Inside,
            );
            let mut arc = Vec::new();
            for i in 0..=16 {
                let a = std::f32::consts::PI * (1.0 - i as f32 / 16.0);
                arc.push(p(12.0 + 6.0 * a.cos(), 11.0 + 6.0 * a.sin()));
            }
            line(&arc);
            line(&[p(12.0, 17.0), p(12.0, 20.5)]);
        }
        WbIcon::SendArrow => {
            polygon(&[
                p(12.0, 4.2),
                p(19.0, 14.6),
                p(14.7, 14.6),
                p(14.7, 19.8),
                p(9.3, 19.8),
                p(9.3, 14.6),
                p(5.0, 14.6),
            ]);
        }
        WbIcon::Share => {
            line(&[p(12.0, 15.0), p(12.0, 3.8)]);
            line(&[p(8.4, 7.2), p(12.0, 3.6), p(15.6, 7.2)]);
            line(&[
                p(6.0, 12.5),
                p(6.0, 17.5),
                p(6.8, 19.3),
                p(8.4, 20.4),
                p(15.6, 20.4),
                p(17.2, 19.3),
                p(18.0, 17.5),
                p(18.0, 12.5),
            ]);
        }
        WbIcon::Stop => {
            let r = Rect::from_center_size(p(12.0, 12.0), vec2(8.0 * k, 8.0 * k));
            painter.rect_filled(
                r,
                CornerRadius::same((1.5 * k).round().max(1.0) as u8),
                color,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 页面局部状态（存 egui 临时内存，按 ctx 生命周期存活）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum WbMenu {
    Skill,
    Permission,
    Mode,
    Document,
}

#[derive(Clone)]
struct WbPageState {
    sidebar_collapsed: bool,
    search_open: bool,
    search_query: String,
    search_focus: bool,
    menu_open: Option<WbMenu>,
    /// 当前选中的技能 id（内置 + 本地技能包）。
    selected_skill: Option<String>,
    /// 手动「记住一条」弹层状态。
    memory_dialog_open: bool,
    memory_text: String,
    memory_scope: usize,
    /// 侧栏「能力中心」请求打开设置页。
    open_settings_requested: bool,
    research_on: bool,
    web_search_on: bool,
    /// 临时提示条（文案 + 过期时间，秒）。
    toast: Option<(String, f64)>,
    /// 新发送的用户消息上浮淡入动画：(会话下标, 条目下标, 起始时间)。
    float_up: Option<(usize, usize, f64)>,
    /// 已经弹过提示条的上一次 `panel.notice` 文本，避免同一条提示反复弹出。
    last_notice: String,
}

impl Default for WbPageState {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            search_open: false,
            search_query: String::new(),
            search_focus: false,
            menu_open: None,
            selected_skill: None,
            memory_dialog_open: false,
            memory_text: String::new(),
            memory_scope: 0,
            open_settings_requested: false,
            research_on: false,
            web_search_on: false,
            toast: None,
            float_up: None,
            last_notice: String::new(),
        }
    }
}

impl WbPageState {
    fn toast(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.toast = Some((text.into(), now + 1.8));
    }
}

/// 会话在侧栏与主标题里显示的名字：还没发过消息的「会话 N」按原型显示为「新建任务」。
fn session_display_title(session: &SessionView) -> String {
    if session.items.is_empty() && session.title.starts_with("会话 ") {
        "新建任务".to_string()
    } else {
        session.title.clone()
    }
}

fn session_time_label(session: &SessionView) -> String {
    let Some(t) = session.updated_at else {
        return "刚刚".to_string();
    };
    let secs = t.elapsed().as_secs();
    if secs < 60 {
        "刚刚".to_string()
    } else if secs < 3600 {
        format!("{} 分钟前", secs / 60)
    } else if secs < 86_400 {
        format!("{} 小时前", secs / 3600)
    } else {
        format!("{} 天前", secs / 86_400)
    }
}

fn inset_x(rect: Rect, left: f32, right: f32) -> Rect {
    Rect::from_min_max(
        pos2(rect.left() + left, rect.top()),
        pos2(rect.right() - right, rect.bottom()),
    )
}

// ---------------------------------------------------------------------------
// 通用按钮控件
// ---------------------------------------------------------------------------

fn wb_icon_button(
    ui: &mut egui::Ui,
    wb: &WbPal,
    icon: WbIcon,
    active: bool,
    tip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    if active || resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            if active { wb.active } else { wb.hover },
        );
    }
    let color = if resp.hovered() || active {
        wb.icon_hover
    } else {
        wb.icon_color
    };
    paint_wb_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(15.0, 15.0)),
        icon,
        color,
        1.65,
    );
    resp.on_hover_text(tip)
}

enum WbBtnKind {
    Normal,
    Danger,
    Active {
        bg: Color32,
        fg: Color32,
        hover_bg: Color32,
    },
}

fn wb_text_button(
    ui: &mut egui::Ui,
    wb: &WbPal,
    label: &str,
    icon: Option<WbIcon>,
    chevron: bool,
    kind: WbBtnKind,
) -> egui::Response {
    let font = FontId::proportional(12.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), wb.text_btn_text)
        .size()
        .x;
    let icon_w = if icon.is_some() { 14.0 + 5.0 } else { 0.0 };
    let chev_w = if chevron { 4.0 + 11.0 } else { 0.0 };
    let w = 7.0 + icon_w + text_w + chev_w + 7.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let hovered = resp.hovered();
    let (fg, bg) = match kind {
        WbBtnKind::Normal => (
            wb.text_btn_text,
            if hovered {
                Some(wb.text_btn_hover)
            } else {
                None
            },
        ),
        WbBtnKind::Danger => (
            wb.danger,
            if hovered {
                Some(wb.text_btn_hover)
            } else {
                None
            },
        ),
        WbBtnKind::Active { bg, fg, hover_bg } => (fg, Some(if hovered { hover_bg } else { bg })),
    };
    if let Some(bg) = bg {
        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    }
    let mut x = rect.left() + 7.0;
    if let Some(icon) = icon {
        paint_wb_icon(
            ui.painter(),
            Rect::from_center_size(pos2(x + 7.0, rect.center().y), vec2(14.0, 14.0)),
            icon,
            fg,
            1.65,
        );
        x += 14.0 + 5.0;
    }
    ui.painter().text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    x += text_w;
    if chevron {
        paint_wb_icon(
            ui.painter(),
            Rect::from_center_size(pos2(x + 4.0 + 5.5, rect.center().y + 0.5), vec2(11.0, 11.0)),
            WbIcon::Chevron,
            fg.gamma_multiply(0.75),
            1.65,
        );
    }
    resp
}

/// 模型选择按钮：与原型文字按钮同形，左侧是品牌双星光，右侧是下拉箭头。
fn wb_model_chip(
    ui: &mut egui::Ui,
    wb: &WbPal,
    label: &str,
    open: bool,
    max_text_w: f32,
) -> (egui::Response, Rect) {
    let font = FontId::proportional(12.5);
    let label = truncate_to_px(label, max_text_w, 12.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), wb.text_btn_text)
        .size()
        .x;
    let w = 7.0 + 13.0 + 5.0 + text_w + 4.0 + 11.0 + 7.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let hovered = resp.hovered();
    if hovered || open {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(7), wb.text_btn_hover);
    }
    let fg = wb.text_btn_text;
    paint_sparkle(
        ui.painter(),
        pos2(rect.left() + 7.0 + 6.5, rect.center().y),
        5.0,
        wb.accent,
    );
    let tx = rect.left() + 7.0 + 13.0 + 5.0;
    ui.painter().text(
        pos2(tx, rect.center().y),
        Align2::LEFT_CENTER,
        &label,
        font,
        fg,
    );
    paint_wb_icon(
        ui.painter(),
        Rect::from_center_size(
            pos2(tx + text_w + 4.0 + 5.5, rect.center().y + 0.5),
            vec2(11.0, 11.0),
        ),
        WbIcon::Chevron,
        fg.gamma_multiply(0.75),
        1.65,
    );
    (resp, rect)
}

/// 下拉菜单项（原型 `.menu`）：出现在触发按钮正上方，右边缘对齐触发按钮。
fn wb_menu_popup(
    ctx: &egui::Context,
    wb: &WbPal,
    ui: &egui::Ui,
    id_salt: &str,
    anchor: Rect,
    items: &[String],
    selected: Option<usize>,
    min_w: f32,
) -> (Option<usize>, Rect) {
    let font = FontId::proportional(12.0);
    let max_text = items
        .iter()
        .map(|s| {
            ui.painter()
                .layout_no_wrap(s.clone(), font.clone(), wb.menu_text)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    let menu_w = (max_text + 18.0 + 18.0 + 10.0).max(min_w);
    let item_h = 30.0_f32;
    let menu_h = 5.0 + 5.0 + items.len() as f32 * item_h;
    let screen = ctx.content_rect();
    let x = (anchor.right() - menu_w).clamp(
        screen.left() + 8.0,
        (screen.right() - menu_w - 8.0).max(screen.left() + 8.0),
    );
    let y = (anchor.top() - 6.0 - menu_h).max(screen.top() + 8.0);
    let mut clicked = None;
    let area = egui::Area::new(egui::Id::new(("markd_ai_wb_menu", id_salt.to_string())))
        .order(Order::Foreground)
        .fade_in(false)
        .fixed_pos(pos2(x, y))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(wb.menu_bg)
                .stroke(Stroke::new(1.0, wb.menu_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(5))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: if wb.menu_bg == Color32::WHITE {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 30)
                    } else {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
                    },
                })
                .show(ui, |ui| {
                    ui.set_width(menu_w - 10.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (i, item) in items.iter().enumerate() {
                        let (r, resp) =
                            ui.allocate_exact_size(vec2(menu_w - 10.0, item_h), Sense::click());
                        let is_sel = selected == Some(i);
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(r, CornerRadius::same(6), wb.menu_hover);
                        }
                        let fg = wb.menu_text;
                        if is_sel {
                            ui.painter().text(
                                pos2(r.left() + 9.0, r.center().y),
                                Align2::LEFT_CENTER,
                                item,
                                font.clone(),
                                fg,
                            );
                            ui.painter().text(
                                pos2(r.right() - 9.0, r.center().y),
                                Align2::RIGHT_CENTER,
                                "✓",
                                FontId::proportional(11.0),
                                wb.text_sub,
                            );
                        } else {
                            ui.painter().text(
                                pos2(r.left() + 9.0, r.center().y),
                                Align2::LEFT_CENTER,
                                item,
                                font.clone(),
                                fg,
                            );
                        }
                        if resp.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
        });
    (clicked, area.response.rect)
}

// ---------------------------------------------------------------------------
// 主体：MarkdAI 标签页整页
// ---------------------------------------------------------------------------

struct WbMainResult {
    enter_send: bool,
    send_clicked: bool,
    stop_clicked: bool,
}

impl AcpPanel {
    /// MarkdAI 标签页（WorkBuddy 风格）：整页渲染，替代原 `show()` 的嵌入标题栏模式。
    pub fn show_markd_ai_page(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        host: &mut dyn HostAccess,
        input: &mut String,
        focus: &mut bool,
        theme: &Theme,
    ) -> ShowOutcome {
        self.poll(ctx, host);
        self.refresh_proposal_staleness(host);
        let stream_dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.08);
        self.advance_streaming(stream_dt, host);
        if self.streaming.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
            if !self.model_picker_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.cancel_streaming(host, "已停止写入，当前文档已恢复");
            }
        }
        if self.conn == ConnectionState::Ready {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        ui.style_mut().interaction.selectable_labels = true;
        let mut outcome = ShowOutcome::default();
        let mut actions: Vec<UiAction> = Vec::new();
        let pal = acp_palette(theme);
        let wb = WbPal::new(theme);
        let now = ctx.input(|i| i.time);
        let state_id = egui::Id::new(WB_PAGE_STATE_ID);
        let mut state: WbPageState = ui
            .data(|d| d.get_temp::<WbPageState>(state_id))
            .unwrap_or_default();

        // 面板层面的提示（连接失败 / 写入失败等）以短暂提示条弹出一次。
        if let Some(notice) = &self.notice {
            if *notice != state.last_notice {
                state.last_notice = notice.clone();
                state.toast = Some((notice.clone(), now + 4.0));
            }
        }

        let avail = ui.available_rect_before_wrap();
        if avail.width() < 16.0 || avail.height() < 16.0 {
            return outcome;
        }
        ui.allocate_space(avail.size());
        ui.painter().rect_filled(avail, 0.0, wb.main_bg);

        let sidebar_w = if state.sidebar_collapsed {
            0.0
        } else {
            let base: f32 = if avail.width() < 720.0 { 220.0 } else { 268.0 };
            base.min(avail.width() * 0.45)
        };

        if sidebar_w > 0.0 {
            let sb_rect = Rect::from_min_size(avail.min, vec2(sidebar_w, avail.height()));
            self.wb_sidebar(
                ui,
                ctx,
                &wb,
                &mut state,
                &mut actions,
                focus,
                sb_rect,
                sidebar_w,
            );
        }

        let main_rect = Rect::from_min_max(pos2(avail.left() + sidebar_w, avail.top()), avail.max);
        let res = self.wb_main(
            ui,
            ctx,
            host,
            &wb,
            &pal,
            &mut state,
            &mut actions,
            input,
            focus,
            theme,
            main_rect,
            &mut outcome,
            now,
        );

        if res.stop_clicked {
            actions.push(UiAction::Stop);
        }

        // ---------- 提交输入（与旧面板一致：Enter / 发送按钮） ----------
        if res.enter_send || res.send_clicked {
            let typed = input.trim().to_string();
            let skill = state
                .selected_skill
                .as_deref()
                .and_then(|id| self.capabilities.skill(id))
                .cloned();
            let text = match &skill {
                Some(skill) => skill.render_prompt(&typed),
                None => typed.clone(),
            };
            let busy = self
                .current
                .and_then(|idx| self.sessions.get(idx))
                .map(|s| s.busy)
                .unwrap_or(false);
            if !text.trim().is_empty() && busy {
                self.notice = Some("正在回复中，请等待完成或点击停止".to_string());
            } else if !text.trim().is_empty() {
                if self.current.is_some() {
                    // 多文档时先判定指令是否明确指向某篇文档；有歧义就保留输入，不发送。
                    let probe = if typed.is_empty() {
                        text.clone()
                    } else {
                        typed.clone()
                    };
                    if let Err(err) = host.auto_select_document_for_prompt(&probe) {
                        self.notice = Some(err.clone());
                        state.toast(ctx, err);
                    } else {
                        input.clear();
                        state.selected_skill = None;
                        outcome.sent = Some(if typed.is_empty() {
                            text.clone()
                        } else {
                            typed
                        });
                        self.send_text(text, host);
                        if let Some(idx) = self.current {
                            if let Some(s) = self.sessions.get(idx) {
                                if let Some(pos) =
                                    s.items.iter().rposition(|it| matches!(it, Item::User(_)))
                                {
                                    state.float_up = Some((idx, pos, now));
                                }
                            }
                        }
                    }
                } else {
                    self.notice =
                        Some("尚未连接 Agent：请先点击「连接 MarkdAI」并等待会话创建".to_string());
                }
            }
        }

        if state.open_settings_requested {
            state.open_settings_requested = false;
            outcome.open_settings = true;
        }

        for action in actions {
            self.apply_action(action, host);
        }

        // 浮入动画结束后清掉记录，避免无意义重绘。
        if let Some((si, ii, start)) = state.float_up {
            let alive = self
                .sessions
                .get(si)
                .and_then(|s| s.items.get(ii))
                .is_some();
            if !alive || now - start > 0.34 {
                state.float_up = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
        }
        // 定时提示条过期后清掉，并补一帧收起。
        if let Some((_, until)) = &state.toast {
            if *until <= now {
                state.toast = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
            }
        }
        ui.data_mut(|d| d.insert_temp(state_id, state));
        outcome
    }

    // -----------------------------------------------------------------------
    // 左侧会话栏
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn wb_sidebar(
        &self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        wb: &WbPal,
        state: &mut WbPageState,
        actions: &mut Vec<UiAction>,
        focus: &mut bool,
        sb_rect: Rect,
        sidebar_w: f32,
    ) {
        let mut collapse_wanted = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(sb_rect)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_width(sidebar_w);
                ui.painter().rect_filled(sb_rect, 0.0, wb.sidebar_bg);
                ui.painter().vline(
                    sb_rect.right() - 0.5,
                    sb_rect.y_range(),
                    Stroke::new(1.0, wb.sidebar_border),
                );

                // ---- 顶部 52px：品牌 + 侧栏工具（原型中左侧是红绿灯，这里换成 MarkdAI 标识）----
                let (top_row, _) = ui.allocate_exact_size(vec2(sidebar_w, 52.0), Sense::hover());
                let logo = Rect::from_center_size(
                    pos2(top_row.left() + 18.0 + 11.0, top_row.center().y),
                    vec2(22.0, 22.0),
                );
                ui.painter()
                    .rect_filled(logo, CornerRadius::same(6), wb.logo_bg);
                paint_sparkle(
                    ui.painter(),
                    logo.center() + vec2(-1.2, -0.8),
                    6.4,
                    Color32::WHITE,
                );
                paint_sparkle(
                    ui.painter(),
                    logo.center() + vec2(5.0, 4.4),
                    2.7,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 235),
                );
                let (dot_color, dot_tip) = match self.conn {
                    ConnectionState::Disconnected => (Color32::from_rgb(170, 170, 176), "未连接"),
                    ConnectionState::Connecting | ConnectionState::Initializing => {
                        (wb.accent, "连接中")
                    }
                    ConnectionState::Ready => (Color32::from_rgb(40, 200, 64), "已连接"),
                };
                ui.painter().circle_filled(
                    pos2(logo.right() - 0.5, logo.bottom() - 0.5),
                    4.0,
                    wb.sidebar_bg,
                );
                ui.painter().circle_filled(
                    pos2(logo.right() - 0.5, logo.bottom() - 0.5),
                    2.8,
                    dot_color,
                );
                ui.interact(logo, ui.id().with("wb_brand_logo"), Sense::hover())
                    .on_hover_text(format!("MarkdAI · {dot_tip}"));
                ui.painter().text(
                    pos2(logo.right() + 8.0, top_row.center().y - 7.0),
                    Align2::LEFT_CENTER,
                    "MarkdAI",
                    FontId::proportional(13.5),
                    wb.text,
                );
                ui.painter().text(
                    pos2(logo.right() + 8.0, top_row.center().y + 7.5),
                    Align2::LEFT_CENTER,
                    "Markd 自有智能体",
                    FontId::proportional(9.5),
                    wb.text_mute,
                );

                let tools_rect = Rect::from_min_max(
                    pos2(top_row.right() - 16.0 - 92.0, top_row.top()),
                    pos2(top_row.right() - 16.0, top_row.bottom()),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(tools_rect)
                        .layout(Layout::right_to_left(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if wb_icon_button(ui, wb, WbIcon::Filter, false, "筛选").clicked() {
                            state.toast(ctx, "暂无筛选条件");
                        }
                        if wb_icon_button(ui, wb, WbIcon::Search, state.search_open, "搜索会话")
                            .clicked()
                        {
                            state.search_open = !state.search_open;
                            if state.search_open {
                                state.search_focus = true;
                            } else {
                                state.search_query.clear();
                            }
                        }
                        if wb_icon_button(ui, wb, WbIcon::Sidebar, false, "收起侧边栏").clicked()
                        {
                            collapse_wanted = true;
                        }
                    },
                );

                // ---- 主导航 ----
                ui.add_space(14.0);
                let nav: [(&str, WbIcon); 2] = [
                    ("新建任务", WbIcon::PlusCircle),
                    ("能力中心 · 技能 / 记忆 / MCP / 工作流", WbIcon::Expert),
                ];
                for (label, icon) in nav {
                    let (row, resp) = ui.allocate_exact_size(vec2(sidebar_w, 34.0), Sense::click());
                    let item = inset_x(row, 10.0, 10.0).shrink2(vec2(0.0, 1.0));
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(item, CornerRadius::same(7), wb.hover);
                    }
                    paint_wb_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            pos2(item.left() + 8.0 + 8.5, item.center().y),
                            vec2(17.0, 17.0),
                        ),
                        icon,
                        wb.nav_icon,
                        1.65,
                    );
                    let shown = truncate_to_px(label, (sidebar_w - 62.0).max(60.0), 13.0);
                    ui.painter().text(
                        pos2(item.left() + 8.0 + 17.0 + 10.0, item.center().y),
                        Align2::LEFT_CENTER,
                        shown,
                        FontId::proportional(13.0),
                        wb.nav_text,
                    );
                    if resp.clicked() {
                        if label == "新建任务" {
                            let current_empty = self
                                .current
                                .and_then(|i| self.sessions.get(i))
                                .is_some_and(|s| {
                                    s.items.is_empty() && s.title.starts_with("会话 ")
                                });
                            if current_empty {
                                *focus = true;
                                state.toast(ctx, "已就绪，直接输入开始对话");
                            } else {
                                actions.push(UiAction::NewSession);
                                state.toast(ctx, "已新建任务，可以开始对话");
                            }
                        } else {
                            state.open_settings_requested = true;
                        }
                    }
                }

                // ---- 文档工作流（真实模板，点击即运行） ----
                if !self.capabilities.workflows.is_empty() {
                    ui.add_space(8.0);
                    let (lab_row, _) =
                        ui.allocate_exact_size(vec2(sidebar_w, 22.0), Sense::hover());
                    ui.painter().text(
                        pos2(lab_row.left() + 18.0, lab_row.center().y),
                        Align2::LEFT_CENTER,
                        "文档工作流",
                        FontId::proportional(11.0),
                        wb.section_label,
                    );
                    for wf in &self.capabilities.workflows {
                        let (row, resp) =
                            ui.allocate_exact_size(vec2(sidebar_w, 28.0), Sense::click());
                        let item = inset_x(row, 10.0, 10.0);
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(item, CornerRadius::same(7), wb.hover);
                        }
                        paint_wb_icon(
                            ui.painter(),
                            Rect::from_center_size(
                                pos2(item.left() + 8.0 + 7.5, item.center().y),
                                vec2(14.0, 14.0),
                            ),
                            WbIcon::Clock,
                            wb.rec_icon,
                            1.6,
                        );
                        let shown = truncate_to_px(&wf.name, (sidebar_w - 58.0).max(60.0), 12.0);
                        ui.painter().text(
                            pos2(item.left() + 8.0 + 15.0 + 7.0, item.center().y),
                            Align2::LEFT_CENTER,
                            shown,
                            FontId::proportional(12.0),
                            wb.rec_text,
                        );
                        if resp.on_hover_text(wf.description.clone()).clicked() {
                            actions.push(UiAction::RunWorkflow(wf.id.clone()));
                            state.toast(ctx, format!("已触发工作流：{}", wf.name));
                        }
                    }
                    // 最近运行记录：状态、目标文档、时间；有对应会话时可点击跳回。
                    let recent: Vec<_> = self
                        .workflow_history
                        .iter()
                        .rev()
                        .take(5)
                        .cloned()
                        .collect();
                    if !recent.is_empty() {
                        let (lab_row, _) =
                            ui.allocate_exact_size(vec2(sidebar_w, 22.0), Sense::hover());
                        ui.painter().text(
                            pos2(lab_row.left() + 18.0, lab_row.center().y),
                            Align2::LEFT_CENTER,
                            "最近运行",
                            FontId::proportional(10.5),
                            wb.section_label,
                        );
                        for rec in recent {
                            let (row, resp) =
                                ui.allocate_exact_size(vec2(sidebar_w, 38.0), Sense::click());
                            let item = inset_x(row, 10.0, 10.0);
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(item, CornerRadius::same(7), wb.hover);
                            }
                            let status_text = match rec.status.as_str() {
                                "running" => "运行中",
                                "completed" => "已完成",
                                _ => "已停止",
                            };
                            let status_color = match rec.status.as_str() {
                                "running" => Color32::from_rgb(217, 119, 6),
                                "completed" => Color32::from_rgb(22, 163, 74),
                                _ => wb.text_mute,
                            };
                            ui.painter().text(
                                pos2(item.left() + 8.0, item.top() + 11.0),
                                Align2::LEFT_CENTER,
                                truncate_to_px(
                                    &format!("{} · {}", rec.workflow_name, rec.document_title),
                                    (sidebar_w - 84.0).max(60.0),
                                    11.5,
                                ),
                                FontId::proportional(11.5),
                                wb.rec_text,
                            );
                            ui.painter().text(
                                pos2(item.left() + 8.0, item.top() + 26.0),
                                Align2::LEFT_CENTER,
                                truncate_to_px(
                                    &format!(
                                        "{} · {}",
                                        status_text,
                                        short_run_time(&rec.started_at)
                                    ),
                                    (sidebar_w - 62.0).max(60.0),
                                    10.0,
                                ),
                                FontId::proportional(10.0),
                                status_color,
                            );
                            ui.painter().circle_filled(
                                pos2(item.right() - 10.0, item.center().y),
                                3.0,
                                status_color,
                            );
                            let tip = format!(
                                "{}\n目标文档：{}\n状态：{}\n{}",
                                rec.workflow_name, rec.document_title, status_text, rec.summary
                            );
                            if resp.on_hover_text(tip).clicked() {
                                if let Some(sid) = rec.session_id.clone() {
                                    actions.push(UiAction::OpenWorkflowRunSession(sid));
                                } else {
                                    state.toast(ctx, rec.summary.clone());
                                }
                            }
                        }
                    }
                }

                // ---- 「最近」会话列表 ----
                let rem = ui.available_height().max(40.0);
                egui::ScrollArea::vertical()
                    .id_salt("markd_ai_sessions_scroll")
                    .max_height(rem)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(sidebar_w);

                        // 搜索框
                        if state.search_open {
                            ui.add_space(4.0);
                            let (row, _) =
                                ui.allocate_exact_size(vec2(sidebar_w, 30.0), Sense::hover());
                            let field = inset_x(row, 8.0, 8.0);
                            #[allow(deprecated)]
                            let search_id = egui::Id::unique("markd_ai_session_search");
                            let focused = ui.memory(|m| m.has_focus(search_id));
                            ui.painter()
                                .rect_filled(field, CornerRadius::same(7), wb.input_bg);
                            ui.painter().rect_stroke(
                                field,
                                CornerRadius::same(7),
                                Stroke::new(
                                    1.0,
                                    if focused {
                                        wb.input_border_focus
                                    } else {
                                        wb.input_border
                                    },
                                ),
                                StrokeKind::Inside,
                            );
                            let inner = field.shrink2(vec2(9.0, 0.0));
                            ui.scope_builder(
                                UiBuilder::new()
                                    .max_rect(inner)
                                    .layout(Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    ui.visuals_mut().override_text_color = Some(wb.text);
                                    ui.visuals_mut().weak_text_color = Some(wb.placeholder);
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut state.search_query)
                                            .id(search_id)
                                            .frame(egui::Frame::NONE)
                                            .margin(Margin::same(0))
                                            .min_size(vec2(0.0, 30.0))
                                            .align(Align2::LEFT_CENTER)
                                            .font(FontId::proportional(12.0))
                                            .hint_text(RichText::new("搜索会话…").size(12.0))
                                            .desired_width(f32::INFINITY),
                                    );
                                    if state.search_focus {
                                        resp.request_focus();
                                        state.search_focus = false;
                                    }
                                },
                            );
                            ui.add_space(8.0);
                        }

                        let q = state.search_query.trim().to_lowercase();
                        let mut visible: Vec<usize> = (0..self.sessions.len())
                            .rev()
                            .filter(|&i| {
                                q.is_empty()
                                    || session_display_title(&self.sessions[i])
                                        .to_lowercase()
                                        .contains(&q)
                            })
                            .collect();
                        if visible.is_empty() && !self.sessions.is_empty() && !q.is_empty() {
                            visible.clear();
                        }

                        if !self.sessions.is_empty() {
                            ui.add_space(8.0);
                            let (lab_row, _) =
                                ui.allocate_exact_size(vec2(sidebar_w, 24.0), Sense::hover());
                            ui.painter().text(
                                pos2(lab_row.left() + 10.0 + 8.0, lab_row.center().y),
                                Align2::LEFT_CENTER,
                                "最近",
                                FontId::proportional(11.0),
                                wb.section_label,
                            );
                        }

                        let mut last_binding_group: Option<String> = None;
                        for idx in visible {
                            let Some(session) = self.sessions.get(idx) else {
                                continue;
                            };
                            let group = session
                                .binding
                                .document_title
                                .clone()
                                .filter(|t| !t.trim().is_empty())
                                .or_else(|| {
                                    session.binding.workspace_root.as_ref().and_then(|p| {
                                        std::path::Path::new(p)
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                    })
                                })
                                .unwrap_or_else(|| "未绑定文档".to_string());
                            if last_binding_group.as_deref() != Some(group.as_str()) {
                                let (grow, _) =
                                    ui.allocate_exact_size(vec2(sidebar_w, 20.0), Sense::hover());
                                let glabel = format!(
                                    "文档 · {}",
                                    truncate_to_px(&group, (sidebar_w - 46.0).max(60.0), 10.5)
                                );
                                ui.painter().text(
                                    pos2(grow.left() + 18.0, grow.center().y),
                                    Align2::LEFT_CENTER,
                                    glabel,
                                    FontId::proportional(10.5),
                                    wb.section_label,
                                );
                                last_binding_group = Some(group);
                            }
                            let title = session_display_title(session);
                            let time = session_time_label(session);
                            let active = self.current == Some(idx);
                            let (row, resp) =
                                ui.allocate_exact_size(vec2(sidebar_w, 32.0), Sense::click());
                            let item = inset_x(row, 10.0, 10.0);
                            if active {
                                ui.painter()
                                    .rect_filled(item, CornerRadius::same(7), wb.active);
                            } else if resp.hovered() {
                                ui.painter()
                                    .rect_filled(item, CornerRadius::same(7), wb.hover);
                            }
                            paint_wb_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    pos2(item.left() + 8.0 + 7.5, item.center().y),
                                    vec2(15.0, 15.0),
                                ),
                                WbIcon::Chat,
                                wb.rec_icon,
                                1.65,
                            );
                            let del_rect = Rect::from_center_size(
                                pos2(item.right() - 8.0 - 9.0, item.center().y),
                                vec2(18.0, 18.0),
                            );
                            let del_resp = ui.interact(
                                del_rect,
                                ui.id().with(("wb_session_del", idx)),
                                Sense::click(),
                            );
                            let show_del = resp.hovered() || del_resp.hovered();
                            if show_del {
                                if del_resp.hovered() {
                                    ui.painter().rect_filled(
                                        del_rect,
                                        CornerRadius::same(5),
                                        wb.sidebar_border,
                                    );
                                }
                                paint_wb_icon(
                                    ui.painter(),
                                    Rect::from_center_size(del_rect.center(), vec2(11.0, 11.0)),
                                    WbIcon::Close,
                                    if del_resp.hovered() {
                                        wb.icon_hover
                                    } else {
                                        wb.rec_time
                                    },
                                    2.0,
                                );
                            }
                            // 时间标签（删除钮显示时让出位置）
                            let time_right = if show_del {
                                del_rect.left() - 4.0
                            } else {
                                item.right() - 8.0
                            };
                            ui.painter().text(
                                pos2(time_right, item.center().y),
                                Align2::RIGHT_CENTER,
                                &time,
                                FontId::proportional(10.0),
                                wb.rec_time,
                            );
                            let title_left = item.left() + 8.0 + 15.0 + 8.0;
                            let title_max = (time_right - title_left - 24.0).max(24.0);
                            let title = truncate_to_px(&title, title_max, 12.5);
                            ui.painter().text(
                                pos2(title_left, item.center().y),
                                Align2::LEFT_CENTER,
                                &title,
                                FontId::proportional(12.5),
                                wb.rec_text,
                            );
                            if del_resp.clicked() {
                                actions.push(UiAction::CloseSession(idx));
                            } else if resp.clicked() {
                                actions.push(UiAction::SelectSession(idx));
                            }
                        }
                        ui.add_space(10.0);
                    });
            },
        );
        if collapse_wanted {
            state.sidebar_collapsed = true;
        }
    }

    // -----------------------------------------------------------------------
    // 右侧主区
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn wb_main(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        host: &mut dyn HostAccess,
        wb: &WbPal,
        pal: &AcpPalette,
        state: &mut WbPageState,
        actions: &mut Vec<UiAction>,
        input: &mut String,
        focus: &mut bool,
        theme: &Theme,
        main_rect: Rect,
        outcome: &mut ShowOutcome,
        now: f64,
    ) -> WbMainResult {
        let mut res = WbMainResult {
            enter_send: false,
            send_clicked: false,
            stop_clicked: false,
        };

        let busy = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.busy)
            .unwrap_or(false);
        let cancelling = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.cancelling)
            .unwrap_or(false);
        let session_id_now = self.current_session_id().map(str::to_string);
        let active_session_for_input = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .filter(|s| self.selected_agent_id.as_deref() == Some(s.agent_id.as_str()));
        let model_option =
            active_session_for_input.and_then(|s| find_model_option(&s.config_options).cloned());
        let mode_option = active_session_for_input.and_then(|s| {
            s.config_options
                .iter()
                .find(|o| o.category.as_deref() == Some("mode") || o.id == "mode")
                .or_else(|| {
                    s.config_options
                        .iter()
                        .find(|o| o.category.as_deref() == Some("thought_level"))
                })
                .cloned()
        });
        let model_label = match &model_option {
            Some(opt) => match &opt.kind {
                SessionConfigKindInfo::Select {
                    current_value,
                    options,
                } => options
                    .iter()
                    .find(|o| &o.value == current_value)
                    .map(|o| short_model_label(&o.name))
                    .unwrap_or_else(|| short_model_label(current_value)),
                SessionConfigKindInfo::Boolean { .. } => "模型".to_string(),
            },
            None => {
                let cached = self
                    .selected_agent_id
                    .as_deref()
                    .and_then(|id| self.agent_models.get(id))
                    .and_then(|cat| {
                        cat.options
                            .iter()
                            .find(|o| o.value == cat.current_value)
                            .map(|o| short_model_label(&o.name))
                    });
                cached.unwrap_or_else(|| "选择模型".to_string())
            }
        };
        let mode_label = match &mode_option {
            Some(opt) => match &opt.kind {
                SessionConfigKindInfo::Select {
                    current_value,
                    options,
                } => options
                    .iter()
                    .find(|o| &o.value == current_value)
                    .map(|o| o.name.clone())
                    .unwrap_or_else(|| "标准".to_string()),
                SessionConfigKindInfo::Boolean { .. } => "标准".to_string(),
            },
            None => "标准".to_string(),
        };
        let context_file = host.current_context_file();
        let editor_ctx = host.editor_context();
        let open_docs = host.open_documents();
        let current_doc_id = host.current_document_id();

        // 当前会话标题（侧栏同名规则）
        let current_title = self
            .current
            .and_then(|i| self.sessions.get(i))
            .map(session_display_title)
            .unwrap_or_else(|| "新建任务".to_string());

        // 输入框 Enter 发送判定（与旧面板一致）
        #[allow(deprecated)]
        let input_id = egui::Id::unique(INPUT_ID);
        let enter_send = ui.memory(|m| m.has_focus(input_id))
            && ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::Enter,
                            pressed: true,
                            modifiers,
                            ..
                        } if !modifiers.shift && !modifiers.ctrl && !modifiers.command
                    )
                })
            });
        if enter_send {
            ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            });
        }
        res.enter_send = enter_send;

        let title_font = FontId::proportional(15.0);
        let mut model_chip_anchor: Option<Rect> = None;

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(main_rect)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_width(main_rect.width());
                ui.painter().rect_filled(main_rect, 0.0, wb.main_bg);

                // ---- 顶栏：标题 + 右侧工具 ----
                let (top_row, _) =
                    ui.allocate_exact_size(vec2(main_rect.width(), 52.0), Sense::hover());
                let tools_w = 74.0 + 2.0 + 28.0 * 3.0 + 4.0;
                let title_max = (top_row.width() - 22.0 - 18.0 - tools_w - 8.0).max(40.0);
                let title = truncate_to_px(&current_title, title_max, 15.0);
                ui.painter().text(
                    pos2(top_row.left() + 22.0, top_row.center().y),
                    Align2::LEFT_CENTER,
                    &title,
                    title_font.clone(),
                    wb.text,
                );
                let tools_rect = Rect::from_min_max(
                    pos2(top_row.right() - 18.0 - tools_w, top_row.top()),
                    pos2(top_row.right() - 18.0, top_row.bottom()),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(tools_rect)
                        .layout(Layout::right_to_left(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let mut toggle_collapse = false;
                        let mut open_search = false;
                        let mut share_clicked = false;
                        if wb_icon_button(ui, wb, WbIcon::Sidebar, false, "显示/隐藏侧边栏")
                            .clicked()
                        {
                            toggle_collapse = true;
                        }
                        if wb_icon_button(ui, wb, WbIcon::Share, false, "分享").clicked() {
                            share_clicked = true;
                        }
                        if wb_icon_button(ui, wb, WbIcon::Search, false, "搜索").clicked() {
                            open_search = true;
                        }
                        if wb_text_button(ui, wb, "模型配置", None, false, WbBtnKind::Normal)
                            .on_hover_text("服务商 / 协议 / 模型 / API Key / 联网搜索")
                            .clicked()
                        {
                            outcome.open_settings = true;
                        }
                        if toggle_collapse {
                            state.sidebar_collapsed = !state.sidebar_collapsed;
                        }
                        if share_clicked {
                            state.toast(ctx, "已复制分享链接");
                        }
                        if open_search {
                            state.sidebar_collapsed = false;
                            state.search_open = true;
                            state.search_focus = true;
                        }
                    },
                );

                // ---- 底部输入卡尺寸 ----
                let main_w = main_rect.width();
                let col_composer = 820.0_f32.min((main_w - 52.0).max(220.0));
                let text_w = (col_composer - 16.0 - 14.0 - 2.0).max(80.0);
                let ta_font = FontId::proportional(13.5);
                let galley =
                    ui.painter()
                        .layout(input.clone(), ta_font.clone(), wb.textarea_text, text_w);
                let row_h = galley
                    .rows
                    .first()
                    .map(|r| r.height())
                    .unwrap_or(17.0)
                    .max(14.0);
                let lines = galley.rows.len().max(1);
                let textarea_h = ((lines as f32) * row_h + 6.0).clamp(44.0, 150.0);
                let composer_h = textarea_h + 66.0 + 32.0;
                let footnote_h = 14.0;
                let footer_h = 8.0 + composer_h + 8.0 + footnote_h + 10.0 + 4.0;

                // ---- 聊天滚动区 ----
                let chat_rect = Rect::from_min_max(
                    pos2(main_rect.left(), main_rect.top() + 52.0),
                    pos2(
                        main_rect.right(),
                        (main_rect.bottom() - footer_h).max(main_rect.top() + 52.0),
                    ),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(chat_rect)
                        .layout(Layout::top_down(egui::Align::Min)),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt((INPUT_ID, "wb_chat"))
                            .max_height(chat_rect.height())
                            .auto_shrink([false, false])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                let w = ui.available_width();
                                let col_w = 780.0_f32.min((w - 60.0).max(220.0));
                                let pad_l = ((w - col_w) * 0.5).max(0.0);
                                ui.add_space(20.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(pad_l);
                                    ui.vertical(|ui| {
                                        ui.set_width(col_w);
                                        self.wb_chat_column(
                                            ui,
                                            wb,
                                            theme,
                                            state,
                                            actions,
                                            &editor_ctx,
                                            col_w,
                                            session_id_now.as_deref(),
                                            now,
                                        );
                                    });
                                });
                                ui.add_space(16.0);
                            });
                    },
                );

                // ---- 底部（footnote + 输入卡），自底向上排 ----
                let footer_rect = Rect::from_min_max(
                    pos2(main_rect.left(), main_rect.bottom() - footer_h),
                    main_rect.max,
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(footer_rect)
                        .layout(Layout::bottom_up(egui::Align::Center)),
                    |ui| {
                        ui.set_width(footer_rect.width());
                        ui.add_space(10.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new("内容由 AI 生成，请核实重要信息")
                                    .size(10.5)
                                    .color(wb.footnote),
                            )
                            .selectable(false),
                        );
                        ui.add_space(8.0);
                        ui.allocate_ui_with_layout(
                            vec2(col_composer, composer_h),
                            Layout::top_down(egui::Align::Min),
                            |ui| {
                                self.wb_composer(
                                    ui,
                                    ctx,
                                    host,
                                    wb,
                                    pal,
                                    state,
                                    actions,
                                    input,
                                    focus,
                                    &input_id,
                                    &open_docs,
                                    current_doc_id,
                                    textarea_h,
                                    lines,
                                    busy,
                                    cancelling,
                                    &model_label,
                                    &mode_label,
                                    mode_option.as_ref(),
                                    session_id_now.as_deref(),
                                    context_file.as_deref(),
                                    &mut model_chip_anchor,
                                    &mut res,
                                );
                            },
                        );
                        ui.add_space(8.0);
                    },
                );

                // ---- 模型选择弹层（沿用旧面板） ----
                if self.model_picker_open {
                    if let Some(anchor) = model_chip_anchor {
                        self.show_model_picker(ctx, theme, anchor, actions);
                    }
                }
            },
        );

        // ---- 提示条（定时 toast） ----
        let toast_text = state
            .toast
            .as_ref()
            .filter(|(_, until)| *until > now)
            .map(|(text, _)| text.clone());
        if let Some(text) = toast_text {
            paint_wb_toast(ui, wb, main_rect, &text);
        }

        res
    }

    // -----------------------------------------------------------------------
    // 聊天列（气泡 + 时间线 + 权限 / 写入卡片）
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn wb_chat_column(
        &mut self,
        ui: &mut egui::Ui,
        wb: &WbPal,
        theme: &Theme,
        state: &WbPageState,
        actions: &mut Vec<UiAction>,
        editor_ctx: &EditorContext,
        col_w: f32,
        session_id_now: Option<&str>,
        now: f64,
    ) {
        // 未连接 / 连接中 / 正在创建会话：显示居中状态卡
        if self.current.is_none() {
            match self.conn {
                ConnectionState::Disconnected => {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("MarkdAI 尚未连接").size(14.0).color(wb.text));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("连接内置智能体后即可开始对话。")
                                .size(12.0)
                                .color(wb.text_sub),
                        );
                        ui.add_space(12.0);
                        let label = format!(
                            "连接 {}",
                            self.selected_agent()
                                .map(|a| a.name.clone())
                                .unwrap_or_default()
                        );
                        if wb_primary_button(ui, wb, label.trim()).clicked() {
                            actions.push(UiAction::Connect);
                        }
                    });
                    return;
                }
                ConnectionState::Connecting | ConnectionState::Initializing => {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.add_space(8.0);
                        let msg = if self.conn_message.is_empty() {
                            "正在启动 MarkdAI…".to_string()
                        } else {
                            self.conn_message.clone()
                        };
                        ui.label(RichText::new(msg).size(12.5).color(wb.text_sub));
                    });
                    return;
                }
                ConnectionState::Ready => {}
            }
            if self.creating_session {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label(RichText::new("正在创建会话…").size(12.5).color(wb.text_sub));
                });
            }
            return;
        }

        let Some(idx) = self.current else { return };
        if self.sessions.get(idx).is_none() {
            return;
        }
        let session_busy = self.sessions[idx].busy;
        let item_count = self.sessions[idx].items.len();
        let last_assistant = self.sessions[idx]
            .items
            .iter()
            .rposition(|item| matches!(item, Item::Assistant(_)));

        for i in 0..item_count {
            let item = self.sessions[idx].items[i].clone();
            ui.push_id(("wb_item", idx, i), |ui| match &item {
                Item::User(text) => {
                    // 新消息上浮淡入动画（原型：0.28s，translateY(30px) → 0）
                    let mut dy = 0.0_f32;
                    let mut alpha = 1.0_f32;
                    if let Some((si, ii, start)) = state.float_up {
                        if si == idx && ii == i {
                            let t = ((now - start) / 0.28).clamp(0.0, 1.0) as f32;
                            let ease = 1.0 - (1.0 - t).powi(3);
                            dy = 30.0 * (1.0 - ease);
                            alpha = ease.max(0.02);
                        }
                    }
                    if dy > 0.05 {
                        ui.add_space(dy);
                    }
                    ui.scope(|ui| {
                        ui.multiply_opacity(alpha);
                        ui.with_layout(Layout::right_to_left(egui::Align::TOP), |ui| {
                            egui::Frame::new()
                                .fill(wb.bubble_bg)
                                .stroke(Stroke::new(1.0, wb.bubble_border))
                                .corner_radius(CornerRadius {
                                    nw: 15,
                                    ne: 15,
                                    sw: 15,
                                    se: 4,
                                })
                                .inner_margin(Margin {
                                    left: 15,
                                    right: 15,
                                    top: 10,
                                    bottom: 10,
                                })
                                .show(ui, |ui| {
                                    ui.set_max_width((col_w * 0.78 - 32.0).max(80.0));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(text).size(13.5).color(wb.bubble_text),
                                        )
                                        .selectable(true)
                                        .wrap_mode(egui::TextWrapMode::Wrap),
                                    );
                                });
                        });
                    });
                }
                Item::Assistant(text) => {
                    if Some(i) == last_assistant {
                        let session_id = self.sessions[idx].id.clone();
                        let citations = self.memory_citations_for_session(&session_id).to_vec();
                        if !citations.is_empty() {
                            render_memory_citations(ui, wb, &citations, actions);
                        }
                    }
                    ui.add_space(2.0);
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 2,
                            right: 2,
                            top: 2,
                            bottom: 2,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(RichText::new(text).size(13.5).color(wb.text))
                                    .selectable(true)
                                    .wrap_mode(egui::TextWrapMode::Wrap),
                            );
                        });
                    if !session_busy && Some(i) == last_assistant {
                        let last_prompt = self.sessions[idx].items[..i]
                            .iter()
                            .rev()
                            .find_map(|it| match it {
                                Item::User(text) => Some(text.as_str()),
                                _ => None,
                            })
                            .unwrap_or("")
                            .to_string();
                        render_write_actions(
                            ui,
                            theme,
                            &last_prompt,
                            text,
                            editor_ctx,
                            actions,
                            idx,
                            i,
                        );
                        ui.horizontal(|ui| {
                            let remember = egui::Button::new(
                                RichText::new("记住这条回复").size(11.0).color(wb.text_sub),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE);
                            if ui
                                .add(remember)
                                .on_hover_text("保存到显式记忆（当前文档作用域），下次提问自动带上")
                                .clicked()
                            {
                                let snippet: String = text.chars().take(800).collect();
                                actions.push(UiAction::AddMemory {
                                    scope: "document".to_string(),
                                    text: snippet,
                                });
                            }
                        });
                    }
                }
                Item::Proposal(p) => {
                    render_proposal_card(ui, wb, theme, p, actions);
                    ui.add_space(4.0);
                }
                Item::WorkspaceProposal(group_id) => {
                    if let Some(group) = self
                        .workspace_groups()
                        .iter()
                        .find(|g| &g.group_id == group_id)
                    {
                        render_workspace_proposal_card(ui, wb, theme, group, actions);
                    }
                    ui.add_space(4.0);
                }
                other => {
                    render_item(ui, other, theme);
                }
            });
            ui.add_space(8.0);
        }

        // 任务面板（计划进度 / 当前工具 / Shell 可见记录 / 取消按钮）
        let overview = self.task_overview();
        if overview.running
            || overview.plan_total > 0
            || overview.tool_count > 0
            || !overview.shell_entries.is_empty()
        {
            render_task_panel(ui, wb, theme, &overview, actions);
            ui.add_space(6.0);
        }

        // 权限确认卡片 / 覆盖全文确认卡片 / 流式写入进度卡片
        if !self.pending.is_empty() {
            let pending = self.pending.clone();
            for perm in &pending {
                render_permission(ui, perm, theme, actions);
                ui.add_space(4.0);
            }
        }
        if let Some(pending) = self.pending_editor_write.take() {
            render_write_confirm(ui, theme, &pending, actions);
            ui.add_space(4.0);
            self.pending_editor_write = Some(pending);
        }
        if self.streaming_progress_card(ui, theme) {
            actions.push(UiAction::Stop);
        }
        let _ = session_id_now;
    }

    // -----------------------------------------------------------------------
    // 输入卡 + 按钮行 + 下拉菜单
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn wb_composer(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        host: &mut dyn HostAccess,
        wb: &WbPal,
        pal: &AcpPalette,
        state: &mut WbPageState,
        actions: &mut Vec<UiAction>,
        input: &mut String,
        focus: &mut bool,
        input_id: &egui::Id,
        open_docs: &[OpenDocumentInfo],
        current_doc_id: Option<u64>,
        textarea_h: f32,
        lines: usize,
        busy: bool,
        cancelling: bool,
        model_label: &str,
        mode_label: &str,
        mode_option: Option<&SessionConfigOptionInfo>,
        session_id_now: Option<&str>,
        context_file: Option<&std::path::Path>,
        model_chip_anchor: &mut Option<Rect>,
        res: &mut WbMainResult,
    ) {
        let has_focus = ui.memory(|m| m.has_focus(*input_id));
        let card_border = if has_focus || self.model_picker_open {
            wb.composer_border_focus
        } else {
            wb.composer_border
        };
        let card_fill = if has_focus {
            wb.composer_bg_focus
        } else {
            wb.composer_bg
        };

        let frame_resp = egui::Frame::new()
            .fill(card_fill)
            .stroke(Stroke::new(1.0, card_border))
            .corner_radius(CornerRadius::same(14))
            .shadow(egui::Shadow {
                offset: [0, 2],
                blur: 12,
                spread: 0,
                color: wb.shadow,
            })
            .inner_margin(Margin {
                left: 16,
                right: 14,
                top: 16,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.visuals_mut().override_text_color = Some(wb.textarea_text);
                ui.visuals_mut().weak_text_color = Some(wb.placeholder);
                // 文本选区配色沿用主题 accent
                ui.visuals_mut().selection.bg_fill = pal.accent.gamma_multiply(0.35);
                let mut document_rect = Rect::NOTHING;
                if !open_docs.is_empty() {
                    let current = open_docs
                        .iter()
                        .find(|d| Some(d.id) == current_doc_id)
                        .or_else(|| open_docs.first());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new("写入目标").size(11.5).color(wb.placeholder));
                        if let Some(cur) = current {
                            let full = cur.display_label();
                            let mut shown: String = full.chars().take(34).collect();
                            if full.chars().count() > 34 {
                                shown.push('…');
                            }
                            let font = FontId::proportional(11.5);
                            let text_w = ui
                                .painter()
                                .layout_no_wrap(shown.clone(), font.clone(), wb.text_sub)
                                .size()
                                .x;
                            let w = (text_w + 28.0).min((ui.available_width() + 40.0).max(90.0));
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
                            document_rect = rect;
                            let hovered =
                                resp.hovered() || state.menu_open == Some(WbMenu::Document);
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(6),
                                if hovered {
                                    wb.menu_hover
                                } else {
                                    wb.text_btn_hover.gamma_multiply(0.55)
                                },
                            );
                            ui.painter().text(
                                pos2(rect.left() + 9.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                shown,
                                font,
                                wb.text_sub,
                            );
                            paint_wb_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    pos2(rect.right() - 11.0, rect.center().y + 0.5),
                                    vec2(10.0, 10.0),
                                ),
                                WbIcon::Chevron,
                                wb.text_sub.gamma_multiply(0.75),
                                1.5,
                            );
                            if resp
                                .on_hover_text("选择 MarkdAI 要写入/读取的文档")
                                .clicked()
                            {
                                state.menu_open = if state.menu_open == Some(WbMenu::Document) {
                                    None
                                } else {
                                    Some(WbMenu::Document)
                                };
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
                let active_skill = state
                    .selected_skill
                    .as_deref()
                    .and_then(|id| self.capabilities.skill(id))
                    .cloned();
                // ---- 上下文胶囊：当前文档块数 / 选区 / 打开文档 / 适用记忆 ----
                let snapshot = host.document_snapshot();
                let mut chips: Vec<String> = Vec::new();
                if snapshot.has_document {
                    chips.push(format!("文档 {} 块", snapshot.block_count));
                }
                if let Some(sel) = &snapshot.selection {
                    chips.push(format!("选区 {} 字", sel.text.chars().count()));
                }
                let open_count = host.open_documents().len();
                if open_count > 1 {
                    chips.push(format!("打开 {open_count} 篇"));
                }
                let mem_count = self.applicable_memory_count(host);
                if mem_count > 0 {
                    chips.push(format!("记忆 {mem_count} 条"));
                }
                // P2-A：工作区索引开启时展示索引规模（缓存 2 秒，避免每帧查库）。
                let ws_cache_key = egui::Id::new("markd-ai-workspace-index-info");
                let ws_cached = ctx
                    .data(|d| d.get_temp::<(f64, crate::host::WorkspaceIndexInfo)>(ws_cache_key));
                let now_ts = ctx.input(|i| i.time);
                let ws_info = match ws_cached {
                    Some((ts, info)) if now_ts - ts < 2.0 => info,
                    _ => {
                        let info = host.workspace_index_info();
                        ctx.data_mut(|d| d.insert_temp(ws_cache_key, (now_ts, info.clone())));
                        info
                    }
                };
                if ws_info.enabled {
                    chips.push(format!("工作区 · 已索引 {} 篇", ws_info.indexed_documents));
                }
                if let Some(skill) = &active_skill {
                    chips.push(format!("技能：{}", skill.name));
                }
                if !chips.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                        for chip in chips {
                            let font = FontId::proportional(10.5);
                            let tw = ui
                                .painter()
                                .layout_no_wrap(chip.clone(), font.clone(), wb.text_sub)
                                .size()
                                .x;
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(tw + 14.0, 18.0), Sense::hover());
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(9),
                                wb.text_btn_hover.gamma_multiply(0.7),
                            );
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                chip,
                                font,
                                wb.text_sub,
                            );
                            let _ = resp;
                        }
                    });
                    ui.add_space(4.0);
                }
                let rows = lines.clamp(2, 7);
                let ta_resp = ui.add_sized(
                    vec2(ui.available_width(), textarea_h),
                    egui::TextEdit::multiline(input)
                        .id(*input_id)
                        .frame(egui::Frame::NONE)
                        .margin(Margin::same(0))
                        .desired_rows(rows)
                        .desired_width(f32::INFINITY)
                        .font(FontId::proportional(13.5))
                        .hint_text(RichText::new("描述任务，Agent 帮你处理").size(13.5)),
                );
                if *focus {
                    ta_resp.request_focus();
                    *focus = false;
                }
                let _ = ta_resp;

                // ---- 斜杠技能菜单：输入 / 开头时按名称实时筛选真实技能 ----
                if input.starts_with('/') && !input.contains('\n') && !input.contains(' ') {
                    let query = input.trim_start_matches('/').to_lowercase();
                    let matches: Vec<_> = self
                        .capabilities
                        .skills
                        .iter()
                        .filter(|s| {
                            query.is_empty()
                                || s.name.to_lowercase().contains(&query)
                                || s.id.to_lowercase().contains(&query)
                        })
                        .take(6)
                        .cloned()
                        .collect();
                    if !matches.is_empty() {
                        egui::Frame::new()
                            .fill(wb.menu_bg)
                            .stroke(Stroke::new(1.0, wb.menu_border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(4))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                for skill in matches {
                                    let row_label =
                                        format!("{}  ·  {}", skill.name, skill.description);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(row_label).size(12.0).color(wb.text),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE),
                                        )
                                        .clicked()
                                    {
                                        state.selected_skill = Some(skill.id.clone());
                                        input.clear();
                                        state.toast(ctx, format!("已选择技能：{}", skill.name));
                                    }
                                }
                            });
                        ui.add_space(4.0);
                    }
                }

                // ---- 「记住一条」手动显式记忆弹层 ----
                if state.memory_dialog_open {
                    egui::Frame::new()
                        .fill(wb.menu_bg)
                        .stroke(Stroke::new(1.0, wb.menu_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("保存到显式记忆（下次提问自动附加）")
                                    .size(12.0)
                                    .color(wb.text_sub),
                            );
                            ui.horizontal(|ui| {
                                for (idx, label) in ["本文档", "工作区", "全局"].iter().enumerate()
                                {
                                    let selected = state.memory_scope == idx;
                                    if ui.selectable_label(selected, *label).clicked() {
                                        state.memory_scope = idx;
                                    }
                                }
                            });
                            ui.add(
                                egui::TextEdit::multiline(&mut state.memory_text)
                                    .desired_rows(2)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("例如：术语「快排」统一写作快速排序"),
                            );
                            ui.horizontal(|ui| {
                                if wb_primary_button(ui, wb, "保存记忆").clicked() {
                                    let text = state.memory_text.trim().to_string();
                                    if text.is_empty() {
                                        state.toast(ctx, "请输入要记住的内容");
                                    } else {
                                        let scope = match state.memory_scope {
                                            1 => "workspace",
                                            2 => "global",
                                            _ => "document",
                                        };
                                        actions.push(UiAction::AddMemory {
                                            scope: scope.to_string(),
                                            text,
                                        });
                                        state.memory_text.clear();
                                        state.memory_dialog_open = false;
                                    }
                                }
                                if wb_text_button(ui, wb, "取消", None, false, WbBtnKind::Normal)
                                    .clicked()
                                {
                                    state.memory_dialog_open = false;
                                    state.memory_text.clear();
                                }
                            });
                        });
                    ui.add_space(4.0);
                }

                ui.add_space(8.0);
                let (bar_rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                let mut skill_rect = Rect::NOTHING;
                let mut perm_rect = Rect::NOTHING;
                let mut mode_rect = Rect::NOTHING;

                // ---- 左侧按钮组 ----
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_max(
                            bar_rect.min,
                            pos2(bar_rect.center().x + bar_rect.width() * 0.1, bar_rect.max.y),
                        ))
                        .layout(Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        // 圆形 ＋（附上当前文档）
                        let attached = self.attach_current && context_file.is_some();
                        let (plus_rect, plus_resp) =
                            ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                        let hovered = plus_resp.hovered();
                        if attached {
                            ui.painter()
                                .circle_filled(plus_rect.center(), 13.0, wb.research_bg);
                        } else if hovered {
                            ui.painter()
                                .circle_filled(plus_rect.center(), 13.0, wb.text_btn_hover);
                        }
                        let plus_stroke = if attached {
                            wb.research_fg
                        } else if hovered {
                            wb.round_add_hover_border
                        } else {
                            wb.round_add_border
                        };
                        ui.painter().circle_stroke(
                            plus_rect.center(),
                            12.5,
                            Stroke::new(1.0, plus_stroke),
                        );
                        paint_wb_icon(
                            ui.painter(),
                            Rect::from_center_size(plus_rect.center(), vec2(13.0, 13.0)),
                            WbIcon::Plus,
                            if attached {
                                wb.research_fg
                            } else if hovered {
                                wb.icon_hover
                            } else {
                                wb.round_add_icon
                            },
                            1.65,
                        );
                        let plus_tip = match (context_file, self.attach_current) {
                            (Some(path), true) => format!(
                                "已附上当前文档：{}（点击取消）",
                                path.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string())
                            ),
                            (Some(_), false) => "附上当前文档".to_string(),
                            (None, _) => "当前没有打开文档".to_string(),
                        };
                        if plus_resp.on_hover_text(plus_tip).clicked() {
                            if context_file.is_some() {
                                self.attach_current = !self.attach_current;
                            } else {
                                self.notice =
                                    Some("当前没有打开文档，无法附上文档上下文".to_string());
                            }
                        }

                        let skill_label = match &active_skill {
                            Some(s) => truncate_to_px(&format!("技能·{}", s.name), 86.0, 12.0),
                            None => "技能".to_string(),
                        };
                        let skill_kind = if active_skill.is_some() {
                            WbBtnKind::Active {
                                bg: wb.research_bg,
                                fg: wb.research_fg,
                                hover_bg: wb.research_hover,
                            }
                        } else {
                            WbBtnKind::Normal
                        };
                        let skill_btn = wb_text_button(
                            ui,
                            wb,
                            &skill_label,
                            Some(WbIcon::Skill),
                            true,
                            skill_kind,
                        );
                        skill_rect = skill_btn.rect;
                        if skill_btn.clicked() {
                            state.menu_open = if state.menu_open == Some(WbMenu::Skill) {
                                None
                            } else {
                                Some(WbMenu::Skill)
                            };
                        }
                        let mem_kind = if state.memory_dialog_open {
                            WbBtnKind::Active {
                                bg: wb.research_bg,
                                fg: wb.research_fg,
                                hover_bg: wb.research_hover,
                            }
                        } else {
                            WbBtnKind::Normal
                        };
                        if wb_text_button(ui, wb, "记住", None, false, mem_kind)
                            .on_hover_text("手动保存一条显式记忆")
                            .clicked()
                        {
                            state.memory_dialog_open = !state.memory_dialog_open;
                            state.menu_open = None;
                        }
                        let research_kind = if state.research_on {
                            WbBtnKind::Active {
                                bg: wb.research_bg,
                                fg: wb.research_fg,
                                hover_bg: wb.research_hover,
                            }
                        } else {
                            WbBtnKind::Normal
                        };
                        if wb_text_button(
                            ui,
                            wb,
                            "思考研究",
                            Some(WbIcon::Research),
                            false,
                            research_kind,
                        )
                        .clicked()
                        {
                            state.research_on = !state.research_on;
                            state.toast(
                                ctx,
                                if state.research_on {
                                    "已开启「思考研究」模式"
                                } else {
                                    "已关闭「思考研究」模式"
                                },
                            );
                        }
                        let search_kind = if state.web_search_on {
                            WbBtnKind::Active {
                                bg: wb.search_bg,
                                fg: wb.search_fg,
                                hover_bg: wb.search_hover,
                            }
                        } else {
                            WbBtnKind::Normal
                        };
                        if wb_text_button(
                            ui,
                            wb,
                            "联网搜索",
                            Some(WbIcon::Globe),
                            false,
                            search_kind,
                        )
                        .clicked()
                        {
                            state.web_search_on = !state.web_search_on;
                            state.toast(
                                ctx,
                                if state.web_search_on {
                                    "已开启「联网搜索」"
                                } else {
                                    "已关闭「联网搜索」"
                                },
                            );
                        }

                        let effective_perm = self.effective_permission_mode();
                        let perm_label = match effective_perm {
                            PermissionMode::FullAccess => "完全访问",
                            PermissionMode::AutoApprove | PermissionMode::PerAgent => "仅当前会话",
                            PermissionMode::Ask => "每次询问",
                        };
                        let perm_kind = if matches!(effective_perm, PermissionMode::FullAccess) {
                            WbBtnKind::Danger
                        } else {
                            WbBtnKind::Normal
                        };
                        let perm_btn = wb_text_button(ui, wb, perm_label, None, true, perm_kind);
                        perm_rect = perm_btn.rect;
                        if perm_btn.clicked() {
                            state.menu_open = if state.menu_open == Some(WbMenu::Permission) {
                                None
                            } else {
                                Some(WbMenu::Permission)
                            };
                        }
                    },
                );

                // ---- 右侧按钮组 ----
                let right_w = 200.0_f32.min(bar_rect.width() * 0.48);
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_max(
                            pos2(bar_rect.right() - right_w, bar_rect.top()),
                            bar_rect.max,
                        ))
                        .layout(Layout::right_to_left(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // 发送 / 停止
                        let (send_rect, send_resp) =
                            ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                        let send_hover = send_resp.hovered() && !cancelling;
                        let (send_bg, send_fg) = if busy {
                            (
                                if send_hover {
                                    Color32::from_rgb(200, 62, 62)
                                } else {
                                    Color32::from_rgb(227, 75, 75)
                                },
                                Color32::WHITE,
                            )
                        } else {
                            (
                                if send_hover {
                                    wb.send_bg_hover
                                } else {
                                    wb.send_bg
                                },
                                wb.send_fg,
                            )
                        };
                        ui.painter()
                            .circle_filled(send_rect.center(), 15.0, send_bg);
                        paint_wb_icon(
                            ui.painter(),
                            Rect::from_center_size(send_rect.center(), vec2(15.0, 15.0)),
                            if busy {
                                WbIcon::Stop
                            } else {
                                WbIcon::SendArrow
                            },
                            send_fg,
                            1.65,
                        );
                        if send_resp
                            .on_hover_text(if busy {
                                if cancelling {
                                    "正在停止…"
                                } else {
                                    "停止生成"
                                }
                            } else {
                                "发送（Enter）"
                            })
                            .clicked()
                            && !cancelling
                        {
                            if busy {
                                res.stop_clicked = true;
                            } else {
                                res.send_clicked = true;
                            }
                        }
                        // 麦克风
                        if wb_icon_button(ui, wb, WbIcon::Mic, false, "语音输入").clicked() {
                            state.toast(ctx, "语音输入（模拟）");
                        }
                        // 模式（标准 ▾）
                        let mode_btn =
                            wb_text_button(ui, wb, mode_label, None, true, WbBtnKind::Normal);
                        mode_rect = mode_btn.rect;
                        if mode_btn.clicked() {
                            if mode_option.is_some() {
                                state.menu_open = if state.menu_open == Some(WbMenu::Mode) {
                                    None
                                } else {
                                    Some(WbMenu::Mode)
                                };
                            } else {
                                state.toast(ctx, "当前智能体未提供模式切换");
                            }
                        }
                        // 模型选择（沿用旧弹层）
                        let (chip_resp, chip_rect) =
                            wb_model_chip(ui, wb, model_label, self.model_picker_open, 128.0);
                        *model_chip_anchor = Some(chip_rect);
                        if chip_resp.on_hover_text("选择智能体与模型").clicked() {
                            self.model_picker_open = !self.model_picker_open;
                            if self.model_picker_open {
                                self.model_picker_focus = true;
                                self.model_picker_search.clear();
                            }
                        }
                    },
                );
                // ---- 下拉菜单 ----
                let mut open_menu_rect: Option<Rect> = None;
                match state.menu_open {
                    Some(WbMenu::Skill) => {
                        let anchor = skill_rect;
                        if anchor.is_positive() {
                            let skills: Vec<_> = self.capabilities.skills.clone();
                            let items: Vec<String> = skills
                                .iter()
                                .map(|s| {
                                    format!(
                                        "{}（{}）",
                                        s.name,
                                        if s.builtin { "内置" } else { "本地" }
                                    )
                                })
                                .collect();
                            let cur = state
                                .selected_skill
                                .as_deref()
                                .and_then(|id| skills.iter().position(|s| s.id == id));
                            let (picked, mr) =
                                wb_menu_popup(ctx, wb, ui, "skill", anchor, &items, cur, 190.0);
                            open_menu_rect = Some(mr);
                            if let Some(i) = picked {
                                if let Some(skill) = skills.get(i) {
                                    if state.selected_skill.as_deref() == Some(skill.id.as_str()) {
                                        state.selected_skill = None;
                                        state.toast(ctx, format!("已取消技能：{}", skill.name));
                                    } else {
                                        state.selected_skill = Some(skill.id.clone());
                                        state.toast(
                                            ctx,
                                            format!(
                                                "已选择技能：{}（发送时套用写作指令）",
                                                skill.name
                                            ),
                                        );
                                    }
                                }
                                state.menu_open = None;
                            }
                        }
                    }
                    Some(WbMenu::Permission) => {
                        let anchor = perm_rect;
                        if anchor.is_positive() {
                            let items: Vec<String> = ["完全访问", "仅当前会话", "每次询问"]
                                .iter()
                                .map(|s| s.to_string())
                                .collect();
                            let cur = match self.effective_permission_mode() {
                                PermissionMode::FullAccess => 0,
                                PermissionMode::AutoApprove | PermissionMode::PerAgent => 1,
                                PermissionMode::Ask => 2,
                            };
                            let (picked, mr) = wb_menu_popup(
                                ctx,
                                wb,
                                ui,
                                "perm",
                                anchor,
                                &items,
                                Some(cur),
                                150.0,
                            );
                            open_menu_rect = Some(mr);
                            if let Some(i) = picked {
                                let mode = match i {
                                    0 => PermissionMode::FullAccess,
                                    1 => PermissionMode::AutoApprove,
                                    _ => PermissionMode::Ask,
                                };
                                self.config.permission_mode = mode;
                                let _ = self.config.save(&self.config_path);
                                state.menu_open = None;
                                state.toast(ctx, format!("权限：{}", items[i]));
                            }
                        }
                    }
                    Some(WbMenu::Mode) => {
                        if let Some(opt) = mode_option {
                            if let SessionConfigKindInfo::Select { options, .. } = &opt.kind {
                                let items: Vec<String> =
                                    options.iter().map(|o| o.name.clone()).collect();
                                let cur = options.iter().position(|o| o.name == mode_label);
                                let anchor = if mode_rect.is_positive() {
                                    mode_rect
                                } else {
                                    Rect::from_min_size(
                                        pos2(bar_rect.right() - 160.0, bar_rect.top()),
                                        vec2(10.0, 10.0),
                                    )
                                };
                                let (picked, mr) =
                                    wb_menu_popup(ctx, wb, ui, "mode", anchor, &items, cur, 120.0);
                                open_menu_rect = Some(mr);
                                if let Some(i) = picked {
                                    if let (Some(session_id), Some(chosen)) =
                                        (session_id_now, options.get(i))
                                    {
                                        actions.push(UiAction::SetConfigOption {
                                            session_id: session_id.to_string(),
                                            config_id: opt.id.clone(),
                                            value: SessionConfigValue::ValueId(
                                                chosen.value.clone(),
                                            ),
                                        });
                                    }
                                    state.menu_open = None;
                                    state.toast(ctx, format!("已切换模式：{}", items[i]));
                                }
                            }
                        }
                    }
                    Some(WbMenu::Document) => {
                        let anchor = document_rect;
                        if anchor.is_positive() {
                            let items: Vec<String> =
                                open_docs.iter().map(|d| d.display_label()).collect();
                            let selected =
                                open_docs.iter().position(|d| Some(d.id) == current_doc_id);
                            let (picked, mr) = wb_menu_popup(
                                ctx, wb, ui, "document", anchor, &items, selected, 220.0,
                            );
                            open_menu_rect = Some(mr);
                            if let Some(i) = picked {
                                if let Some(doc) = open_docs.get(i) {
                                    if self.has_streaming_work() || self.is_write_busy() {
                                        state
                                            .toast(ctx, "已有写入正在进行，请等待完成后再切换文档");
                                    } else {
                                        match host.select_document(&doc.id.to_string()) {
                                            Ok(info) => state.toast(
                                                ctx,
                                                format!("已切换写入目标：{}", info.display_label()),
                                            ),
                                            Err(err) => state.toast(ctx, err),
                                        }
                                    }
                                }
                                state.menu_open = None;
                            }
                        }
                    }
                    None => {}
                }
                if state.menu_open.is_some() {
                    if let Some(mr) = open_menu_rect {
                        if ctx.input(|i| i.pointer.any_pressed()) {
                            let pos = ctx
                                .input(|i| i.pointer.interact_pos())
                                .unwrap_or(Pos2::ZERO);
                            let on_trigger = [skill_rect, perm_rect, mode_rect, document_rect]
                                .iter()
                                .any(|r| r.contains(pos));
                            if !mr.contains(pos) && !on_trigger {
                                state.menu_open = None;
                            }
                        }
                    }
                }
            });
        let _ = frame_resp;
    }
}

/// 主色按钮（连接卡片用）：黑白主按钮，对齐原型 `.send-btn` 的墨色。
fn wb_primary_button(ui: &mut egui::Ui, wb: &WbPal, label: &str) -> egui::Response {
    let font = FontId::proportional(12.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), wb.send_fg)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(vec2(text_w + 28.0, 32.0), Sense::click());
    let bg = if resp.hovered() {
        wb.send_bg_hover
    } else {
        wb.send_bg
    };
    ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        wb.send_fg,
    );
    resp
}

/// 底部提示条（原型 `.toast`）：深色胶囊，水平居中于主区底部。
fn paint_wb_toast(ui: &egui::Ui, wb: &WbPal, main_rect: Rect, text: &str) {
    let font = FontId::proportional(12.0);
    // 过长的面板提示（例如服务端报错）截短并折行，避免药丸横穿整个窗口。
    let mut shown: String = text.chars().take(140).collect();
    if text.chars().count() > 140 {
        shown.push('…');
    }
    let max_w = (main_rect.width() - 120.0).clamp(220.0, 560.0);
    let galley = ui.painter().layout(shown, font, wb.toast_fg, max_w);
    let w = galley.size().x + 28.0;
    let h = 32.0_f32.max(galley.size().y + 16.0);
    let center = pos2(main_rect.center().x, main_rect.bottom() - 26.0 - h * 0.5);
    let rect = Rect::from_center_size(center, vec2(w, h));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), wb.toast_bg);
    ui.painter().galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        wb.toast_fg,
    );
}

/// 内联差异行：`-` 红底、`+` 绿底、上下文灰字，最多展示 24 行。
fn render_proposal_diff_lines(
    ui: &mut egui::Ui,
    wb: &WbPal,
    lines: &[crate::panel::ProposalDiffLine],
) {
    const MAX_VISIBLE: usize = 24;
    egui::Frame::new()
        .fill(if wb.main_bg.r() < 90 {
            Color32::from_rgb(24, 26, 34)
        } else {
            Color32::from_rgb(248, 249, 252)
        })
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for line in lines.iter().take(MAX_VISIBLE) {
                let (prefix, color, fill) = match line.kind {
                    crate::panel::ProposalDiffKind::Removed => (
                        "- ",
                        Color32::from_rgb(190, 58, 58),
                        Some(Color32::from_rgba_unmultiplied(220, 70, 70, 22)),
                    ),
                    crate::panel::ProposalDiffKind::Added => (
                        "+ ",
                        Color32::from_rgb(32, 132, 82),
                        Some(Color32::from_rgba_unmultiplied(40, 160, 90, 22)),
                    ),
                    crate::panel::ProposalDiffKind::Context => ("  ", wb.text_sub, None),
                };
                let text = format!("{prefix}{}", line.text);
                let mut frame = egui::Frame::new();
                if let Some(fill) = fill {
                    frame = frame.fill(fill);
                }
                frame
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::symmetric(4, 1))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(truncate_to_px(&text, 560.0, 11.0))
                                .size(11.0)
                                .monospace()
                                .color(color),
                        );
                    });
            }
            if lines.len() > MAX_VISIBLE {
                ui.label(
                    RichText::new(format!("… 另有 {} 行差异", lines.len() - MAX_VISIBLE))
                        .size(10.5)
                        .color(wb.text_sub),
                );
            }
        });
}

/// P1：内联变更提案卡片（待确认 → 已应用 → 可撤销 / 已拒绝 / 已失效）。
fn render_proposal_card(
    ui: &mut egui::Ui,
    wb: &WbPal,
    theme: &Theme,
    p: &ProposalItem,
    actions: &mut Vec<UiAction>,
) {
    let (status_color, status_label) = match &p.status {
        ProposalStatus::Pending => (Color32::from_rgb(52, 120, 246), "待确认"),
        ProposalStatus::Applied => (Color32::from_rgb(34, 160, 94), "已应用"),
        ProposalStatus::Rejected => (Color32::from_rgb(130, 130, 138), "已拒绝"),
        ProposalStatus::Undone => (Color32::from_rgb(130, 130, 138), "已撤销"),
        ProposalStatus::Stale => (Color32::from_rgb(214, 122, 28), "已失效"),
    };
    egui::Frame::new()
        .fill(wb.menu_bg)
        .stroke(Stroke::new(1.0, status_color.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("变更提案").size(11.0).color(wb.text_sub));
                ui.label(RichText::new(&p.title).size(12.5).strong().color(wb.text));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(status_label).size(11.0).color(status_color));
                });
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!("目标文档：{}", p.target_title))
                    .size(11.5)
                    .color(wb.text_sub),
            );
            if !p.preview.summary.trim().is_empty() {
                ui.label(RichText::new(&p.preview.summary).size(12.0).color(wb.text));
            }
            for ch in p.preview.changes.iter().take(5) {
                let line = format!(
                    "· [{}] {}  +{} / -{}  {}",
                    ch.op, ch.target, ch.added_chars, ch.deleted_chars, ch.summary
                );
                ui.label(
                    RichText::new(truncate_to_px(&line, 520.0, 11.5))
                        .size(11.5)
                        .color(wb.text_sub),
                );
            }
            if p.preview.changes.len() > 5 {
                ui.label(
                    RichText::new(format!("… 另有 {} 处变更", p.preview.changes.len() - 5))
                        .size(11.0)
                        .color(wb.text_sub),
                );
            }
            if !p.diff.is_empty() {
                egui::CollapsingHeader::new(
                    RichText::new(format!("查看差异（{} 行）", p.diff.len()))
                        .size(11.5)
                        .color(wb.text_sub),
                )
                .id_salt(("proposal-diff", p.id.as_str()))
                .default_open(matches!(p.status, ProposalStatus::Pending))
                .show(ui, |ui| {
                    render_proposal_diff_lines(ui, wb, &p.diff);
                });
            }
            if let Some(err) = &p.error {
                ui.label(
                    RichText::new(err)
                        .size(11.5)
                        .color(Color32::from_rgb(210, 70, 70)),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                match &p.status {
                    ProposalStatus::Pending => {
                        if wb_primary_button(ui, wb, "应用写入").clicked() {
                            actions.push(UiAction::ProposalAccept(p.id.clone()));
                        }
                        if wb_text_button(ui, wb, "定位", None, false, WbBtnKind::Normal).clicked()
                        {
                            actions.push(UiAction::ProposalLocate(p.id.clone()));
                        }
                        if wb_text_button(ui, wb, "拒绝", None, false, WbBtnKind::Normal).clicked()
                        {
                            actions.push(UiAction::ProposalReject(p.id.clone()));
                        }
                    }
                    ProposalStatus::Applied => {
                        if wb_text_button(ui, wb, "定位", None, false, WbBtnKind::Normal).clicked()
                        {
                            actions.push(UiAction::ProposalLocate(p.id.clone()));
                        }
                        if wb_text_button(ui, wb, "撤销这次变更", None, false, WbBtnKind::Normal)
                            .clicked()
                        {
                            actions.push(UiAction::ProposalUndo(p.id.clone()));
                        }
                    }
                    ProposalStatus::Rejected | ProposalStatus::Undone | ProposalStatus::Stale => {
                        if wb_text_button(ui, wb, "定位", None, false, WbBtnKind::Normal).clicked()
                        {
                            actions.push(UiAction::ProposalLocate(p.id.clone()));
                        }
                    }
                }
                let _ = theme;
            });
        });
}

/// P1：实时任务面板（计划进度 / 当前工具 / 可见 Shell 记录 / 取消任务）。
fn render_task_panel(
    ui: &mut egui::Ui,
    wb: &WbPal,
    theme: &Theme,
    ov: &TaskOverview,
    actions: &mut Vec<UiAction>,
) {
    egui::Frame::new()
        .fill(wb.menu_bg)
        .stroke(Stroke::new(1.0, wb.menu_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let state_label = if ov.running { "运行中" } else { "已结束" };
                ui.label(RichText::new("任务面板").size(12.0).strong().color(wb.text));
                ui.label(RichText::new(state_label).size(11.0).color(wb.text_sub));
                if ov.plan_total > 0 {
                    ui.label(
                        RichText::new(format!("计划 {}/{}", ov.plan_done, ov.plan_total))
                            .size(11.0)
                            .color(wb.text_sub),
                    );
                }
                if ov.tool_count > 0 {
                    ui.label(
                        RichText::new(format!("工具调用 {} 次", ov.tool_count))
                            .size(11.0)
                            .color(wb.text_sub),
                    );
                }
                if ov.running {
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if wb_text_button(ui, wb, "取消任务", None, false, WbBtnKind::Danger)
                            .clicked()
                        {
                            actions.push(UiAction::Stop);
                        }
                    });
                }
            });
            if !ov.title.trim().is_empty() {
                ui.label(
                    RichText::new(format!("任务：{}", ov.title))
                        .size(11.5)
                        .color(wb.text),
                );
            }
            if let Some(tool) = &ov.current_tool {
                ui.label(
                    RichText::new(format!("当前工具：{tool}"))
                        .size(11.5)
                        .color(wb.text_sub),
                );
            }
            if !ov.shell_entries.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Agent 终端记录")
                        .size(11.0)
                        .color(wb.text_sub),
                );
                for entry in ov.shell_entries.iter().rev().take(4) {
                    ui.label(
                        RichText::new(format!("$ {}  [{}]", entry.command, entry.status))
                            .size(11.0)
                            .color(wb.text),
                    );
                    if !entry.output.trim().is_empty() {
                        let out: String = entry.output.chars().take(120).collect();
                        ui.label(RichText::new(out).size(10.5).color(wb.text_sub));
                    }
                }
            }
            let _ = theme;
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FsHost;
    use markd_core_theme::theme::{Theme, ThemeKind};

    fn flatten_shape_text(shape: egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => {
                for s in v {
                    flatten_shape_text(s, out);
                }
            }
            _ => {}
        }
    }

    struct Harness {
        ctx: egui::Context,
        theme: Theme,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                ctx: egui::Context::default(),
                theme: Theme::get(ThemeKind::Light),
            }
        }

        fn frame(
            &self,
            panel: &mut AcpPanel,
            host: &mut FsHost,
            input: &mut String,
            focus: &mut bool,
        ) -> Vec<String> {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 760.0))),
                ..Default::default()
            };
            let mut out = self.ctx.run_ui(raw, |root| {
                let ctx = root.ctx().clone();
                let theme = self.theme.clone();
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(root, |ui| {
                        let _ = panel.show_markd_ai_page(ui, &ctx, host, input, focus, &theme);
                    });
            });
            out.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &out.shapes {
                flatten_shape_text(clipped.shape.clone(), &mut texts);
            }
            texts
        }
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("markd-ui-acp-wb-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn session_with(id: &str, agent_id: String, title: &str, items: Vec<Item>) -> SessionView {
        SessionView {
            id: id.into(),
            agent_id,
            title: title.into(),
            cwd: std::env::temp_dir(),
            items,
            busy: false,
            cancelling: false,
            transcript: None,
            config_options: vec![SessionConfigOptionInfo {
                id: "model".into(),
                name: "Model".into(),
                description: None,
                category: Some("model".into()),
                kind: SessionConfigKindInfo::Select {
                    current_value: "kimi-k3.2-flash".into(),
                    options: vec![markd_acp::SessionConfigSelectOptionInfo {
                        value: "kimi-k3.2-flash".into(),
                        name: "Moonshot AI / Kimi K3.2 Flash".into(),
                        description: None,
                    }],
                },
            }],
            binding: SessionBinding::default(),
            updated_at: None,
        }
    }

    #[test]
    fn workbuddy_page_renders_chrome_and_composer() {
        let dir = temp_dir("chrome");
        let panel_dir = temp_dir("chrome-panel");
        let mut panel =
            AcpPanel::with_paths(panel_dir.join("config.json"), panel_dir.join("sessions"));
        let mut host = FsHost::new(dir.clone());
        let mut input = String::new();
        let mut focus = false;
        let h = Harness::new();
        h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let texts = h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let all = texts.join("\n");
        for needle in [
            "MarkdAI",
            "Markd 自有智能体",
            "新建任务",
            "能力中心",
            "文档工作流",
            "模型配置",
        ] {
            assert!(all.contains(needle), "缺少文本 `{needle}`:\n{all}");
        }
        for needle in [
            "描述任务，Agent 帮你处理",
            "技能",
            "记住",
            "思考研究",
            "联网搜索",
            "每次询问",
            "标准",
            "内容由 AI 生成，请核实重要信息",
        ] {
            assert!(all.contains(needle), "缺少文本 `{needle}`:\n{all}");
        }
        // 未连接时聊天区给出连接按钮
        assert!(all.contains("MarkdAI 尚未连接"), "{all}");
        assert!(!all.contains("最近文档"), "{all}");
    }

    #[test]
    fn workbuddy_page_renders_bubbles_and_menus() {
        let dir = temp_dir("chat");
        let panel_dir = temp_dir("chat-panel");
        let mut panel =
            AcpPanel::with_paths(panel_dir.join("config.json"), panel_dir.join("sessions"));
        panel.conn = ConnectionState::Ready;
        let agent_id = panel.selected_agent_id.clone().unwrap_or_default();
        panel.sessions.push(session_with(
            "s1",
            agent_id,
            "会话 1".into(),
            vec![
                Item::User("帮我把这段改成表格".into()),
                Item::Assistant("好的，已改成表格。".into()),
            ],
        ));
        panel.current = Some(0);
        let mut host = FsHost::new(dir.clone());
        let mut input = "再补充一行".to_string();
        let mut focus = false;
        let h = Harness::new();
        h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let texts = h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let all = texts.join("\n");
        assert!(all.contains("帮我把这段改成表格"), "{all}");
        assert!(all.contains("好的，已改成表格。"), "{all}");
        assert!(
            all.contains("Kimi K3.2 Flash"),
            "模型 chip 应显示短模型名：\n{all}"
        );
        // 会话标题沿用原名（非空会话不显示「新建任务」）
        assert!(all.contains("会话 1"), "{all}");

        // 打开技能菜单：显示真实内置技能（不再是静态假插件）
        let mut state = WbPageState::default();
        state.menu_open = Some(WbMenu::Skill);
        h.ctx
            .data_mut(|d| d.insert_temp(egui::Id::new(WB_PAGE_STATE_ID), state));
        h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let texts = h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let all = texts.join("\n");
        for needle in ["表格整理", "校对检查", "翻译", "内置"] {
            assert!(all.contains(needle), "技能菜单缺少 `{needle}`:\n{all}");
        }

        // 权限菜单
        let mut state = WbPageState::default();
        state.menu_open = Some(WbMenu::Permission);
        h.ctx
            .data_mut(|d| d.insert_temp(egui::Id::new(WB_PAGE_STATE_ID), state));
        h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let texts = h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let all = texts.join("\n");
        for needle in ["完全访问", "仅当前会话", "每次询问"] {
            assert!(all.contains(needle), "权限菜单缺少 `{needle}`:\n{all}");
        }
    }
    #[test]
    fn p1_slash_menu_lists_real_builtin_skills() {
        let dir = temp_dir("slash");
        let panel_dir = temp_dir("slash-panel");
        let mut panel =
            AcpPanel::with_paths(panel_dir.join("config.json"), panel_dir.join("sessions"));
        let mut host = FsHost::new(dir.clone());
        let mut input = "/表格".to_string();
        let mut focus = false;
        let h = Harness::new();
        h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let texts = h.frame(&mut panel, &mut host, &mut input, &mut focus);
        let all = texts.join("\n");
        assert!(
            all.contains("表格整理"),
            "斜杠菜单应筛出「表格整理」技能:\n{all}"
        );
        assert!(!all.contains("网页开发"), "不应再出现静态假技能:\n{all}");
    }
}

/// 把「YYYY-MM-DD HH:MM:SS」压成「MM-DD HH:MM」，解析失败时原样返回。
fn short_run_time(started_at: &str) -> String {
    started_at
        .split_once(' ')
        .and_then(|(date, time)| {
            let md = date.rsplit_once('-')?.1;
            let hm = time.get(0..5).unwrap_or(time);
            let month = date.split('-').nth(1)?;
            Some(format!("{month}-{md} {hm}"))
        })
        .unwrap_or_else(|| started_at.to_string())
}

/// 本轮注入 Prompt 的记忆引用（可折叠，支持逐条删除）。
fn render_memory_citations(
    ui: &mut egui::Ui,
    wb: &WbPal,
    citations: &[crate::capabilities::MemoryEntry],
    actions: &mut Vec<UiAction>,
) {
    ui.add_space(2.0);
    egui::CollapsingHeader::new(
        RichText::new(format!("使用了 {} 条记忆", citations.len()))
            .size(11.0)
            .color(wb.text_sub),
    )
    .id_salt("markd_ai_memory_citations")
    .default_open(false)
    .show(ui, |ui| {
        ui.set_max_width(ui.available_width());
        for entry in citations {
            let scope = match entry.scope {
                crate::capabilities::MemoryScope::Document => "本文档",
                crate::capabilities::MemoryScope::Workspace => "工作区",
                crate::capabilities::MemoryScope::Global => "全局",
            };
            egui::Frame::new()
                .fill(wb.bubble_bg)
                .stroke(Stroke::new(1.0, wb.bubble_border))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(scope).size(10.5).color(wb.text_mute));
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            let del = egui::Button::new(
                                RichText::new("删除").size(10.5).color(wb.text_sub),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE);
                            if ui
                                .add(del)
                                .on_hover_text("从显式记忆中删除，后续提问不再携带")
                                .clicked()
                            {
                                actions.push(UiAction::RemoveMemory(entry.id.clone()));
                            }
                        });
                    });
                    let shown =
                        truncate_to_px(&entry.text, (ui.available_width() - 8.0).max(60.0), 11.5);
                    ui.add(
                        egui::Label::new(RichText::new(shown).size(11.5).color(wb.rec_text))
                            .selectable(true)
                            .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
            ui.add_space(4.0);
        }
    });
}

/// P2-B：对话流中的跨文档提案组卡片（路径列表 / 每篇状态 / 跳转审阅窗口）。
fn render_workspace_proposal_card(
    ui: &mut egui::Ui,
    wb: &WbPal,
    theme: &Theme,
    group: &WorkspaceProposalGroup,
    actions: &mut Vec<UiAction>,
) {
    let pending = group
        .items
        .iter()
        .filter(|it| it.status == WorkspaceItemStatus::Pending)
        .count();
    let conflict = group
        .items
        .iter()
        .filter(|it| {
            matches!(
                it.status,
                WorkspaceItemStatus::Conflict | WorkspaceItemStatus::Missing
            )
        })
        .count();
    egui::Frame::new()
        .fill(wb.composer_bg)
        .stroke(Stroke::new(1.0, wb.composer_border))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("AI 建议修改 {} 篇文档", group.items.len()))
                        .strong()
                        .size(12.0)
                        .color(wb.text),
                );
                let (label, color) = if group.undone {
                    ("已全部撤销", wb.text_sub)
                } else if pending == 0 && conflict == 0 {
                    ("已处理", theme.accent)
                } else if conflict > 0 {
                    (
                        &format!("{pending} 篇待确认 · {conflict} 篇冲突") as &str,
                        egui::Color32::from_rgb(207, 116, 45),
                    )
                } else {
                    (&format!("{pending} 篇待确认") as &str, theme.accent)
                };
                ui.label(RichText::new(label).size(10.5).color(color));
            });
            if !group.intent.trim().is_empty() {
                ui.label(RichText::new(&group.intent).size(11.0).color(wb.text_sub));
            }
            for item in &group.items {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("• {}", item.path))
                            .size(11.0)
                            .color(wb.text),
                    );
                    ui.label(
                        RichText::new(format!("+{} -{}", item.added_chars, item.deleted_chars))
                            .size(10.5)
                            .color(wb.text_sub),
                    );
                    ui.label(RichText::new(item.status.label()).size(10.5).color(
                        match item.status {
                            WorkspaceItemStatus::Pending => theme.accent,
                            WorkspaceItemStatus::Conflict | WorkspaceItemStatus::Missing => {
                                egui::Color32::from_rgb(207, 116, 45)
                            }
                            _ => wb.text_sub,
                        },
                    ));
                });
            }
            if let Some(msg) = &group.message {
                ui.label(RichText::new(msg).size(10.5).color(wb.text_sub));
            }
            ui.add_space(4.0);
            let btn = egui::Button::new(RichText::new("审阅全部").size(11.0).color(Color32::WHITE))
                .fill(theme.accent)
                .stroke(Stroke::NONE)
                .corner_radius(egui::CornerRadius::same(6));
            if ui.add(btn).clicked() {
                actions.push(UiAction::OpenWorkspaceReview(group.group_id.clone()));
            }
        });
}

enum WorkspaceReviewAction {
    Select(String),
    Toggle(String),
    Accept(String),
    Reject(String),
    Regenerate(String),
    Locate(String),
    SelectAll,
    AcceptSelected,
    RejectAll,
    UndoAll,
    Close,
}

impl AcpPanel {
    /// P2-B：跨文档提案审阅窗口（路径列表 / 单篇 diff / 勾选应用 / 逐篇接受拒绝 / 批量撤销）。
    pub fn show_workspace_review_window(
        &mut self,
        ctx: &egui::Context,
        host: &mut dyn HostAccess,
        theme: &Theme,
    ) {
        if !self.workspace_review_open {
            return;
        }
        self.refresh_workspace_proposal_staleness(host);
        let Some(group) = self.active_workspace_group().cloned() else {
            self.workspace_review_open = false;
            return;
        };
        let pending_count = group
            .items
            .iter()
            .filter(|it| it.status == WorkspaceItemStatus::Pending)
            .count();
        let applied_count = group
            .items
            .iter()
            .filter(|it| it.status == WorkspaceItemStatus::Applied)
            .count();
        let selected_id = self
            .workspace_review_selected
            .clone()
            .filter(|id| group.items.iter().any(|it| &it.id == id))
            .or_else(|| group.items.first().map(|it| it.id.clone()));
        let mut open = true;
        let mut actions: Vec<WorkspaceReviewAction> = Vec::new();
        let card_bg = theme.panel;
        let border = theme.border;
        let text_color = theme.text;
        let dim = theme.dim;
        let accent = theme.accent;
        egui::Window::new("审阅跨文档提案")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(860.0)
            .default_height(540.0)
            .min_width(680.0)
            .min_height(420.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("AI 建议修改 {} 篇文档", group.items.len()))
                            .strong()
                            .size(14.0)
                            .color(text_color),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{pending_count} 篇待确认 · {applied_count} 篇已应用"
                        ))
                        .size(11.5)
                        .color(dim),
                    );
                });
                if !group.intent.trim().is_empty() {
                    ui.label(RichText::new(&group.intent).size(12.0).color(dim));
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            pending_count > 0,
                            egui::Button::new(RichText::new("全选可应用").size(11.5)),
                        )
                        .clicked()
                    {
                        actions.push(WorkspaceReviewAction::SelectAll);
                    }
                    let apply_btn = egui::Button::new(
                        RichText::new("应用所选").size(11.5).color(Color32::WHITE),
                    )
                    .fill(accent)
                    .stroke(Stroke::NONE);
                    if ui
                        .add_enabled(pending_count > 0, apply_btn)
                        .on_hover_text("只应用已勾选且无冲突的文档；逐篇提交，部分失败会逐篇报告")
                        .clicked()
                    {
                        actions.push(WorkspaceReviewAction::AcceptSelected);
                    }
                    let reject_all = egui::Button::new(RichText::new("全部拒绝").size(11.5));
                    if ui.add_enabled(pending_count > 0, reject_all).clicked() {
                        actions.push(WorkspaceReviewAction::RejectAll);
                    }
                    let undo_btn = egui::Button::new(RichText::new("撤销全部").size(11.5));
                    if ui
                        .add_enabled(applied_count > 0, undo_btn)
                        .on_hover_text("逆序撤销已应用文档；若某篇之后又被修改会跳过并报告")
                        .clicked()
                    {
                        actions.push(WorkspaceReviewAction::UndoAll);
                    }
                    if ui.button(RichText::new("关闭").size(11.5)).clicked() {
                        actions.push(WorkspaceReviewAction::Close);
                    }
                });
                if let Some(msg) = &group.message {
                    ui.add_space(2.0);
                    ui.label(RichText::new(msg).size(11.0).color(dim));
                }
                ui.add_space(6.0);
                ui.separator();
                ui.horizontal_top(|ui| {
                    // 左侧：路径列表 + 每篇状态 + 勾选。
                    ui.allocate_ui_with_layout(
                        vec2(300.0, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("workspace_review_list")
                                .max_height(390.0)
                                .show(ui, |ui| {
                                    for item in &group.items {
                                        let is_selected =
                                            selected_id.as_deref() == Some(item.id.as_str());
                                        egui::Frame::new()
                                            .fill(if is_selected {
                                                theme.bg
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::new(
                                                1.0,
                                                if is_selected { accent } else { border },
                                            ))
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(7, 5))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal_wrapped(|ui| {
                                                    let mut checked = item.selected;
                                                    let resp = ui.add_enabled(
                                                        item.status == WorkspaceItemStatus::Pending,
                                                        egui::Checkbox::without_text(&mut checked),
                                                    );
                                                    if resp.changed() {
                                                        actions.push(
                                                            WorkspaceReviewAction::Toggle(
                                                                item.id.clone(),
                                                            ),
                                                        );
                                                    }
                                                    if ui
                                                        .selectable_label(
                                                            is_selected,
                                                            RichText::new(&item.path)
                                                                .size(11.5)
                                                                .color(text_color),
                                                        )
                                                        .clicked()
                                                    {
                                                        actions.push(
                                                            WorkspaceReviewAction::Select(
                                                                item.id.clone(),
                                                            ),
                                                        );
                                                    }
                                                });
                                                ui.label(
                                                    RichText::new(format!(
                                                        "+{} -{} 字 · {}",
                                                        item.added_chars,
                                                        item.deleted_chars,
                                                        item.status.label()
                                                    ))
                                                    .size(10.5)
                                                    .color(match item.status {
                                                        WorkspaceItemStatus::Conflict
                                                        | WorkspaceItemStatus::Missing => {
                                                            Color32::from_rgb(207, 116, 45)
                                                        }
                                                        _ => dim,
                                                    }),
                                                );
                                                if let Some(err) = &item.error {
                                                    ui.label(
                                                        RichText::new(err)
                                                            .size(10.0)
                                                            .color(Color32::from_rgb(207, 116, 45)),
                                                    );
                                                }
                                            });
                                        ui.add_space(4.0);
                                    }
                                });
                        },
                    );
                    ui.separator();
                    // 右侧：选中项详情 + diff + 逐篇动作。
                    let selected_item = selected_id
                        .as_deref()
                        .and_then(|id| group.items.iter().find(|it| it.id == id))
                        .or_else(|| group.items.first());
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            if let Some(item) = selected_item {
                                ui.label(
                                    RichText::new(&item.title)
                                        .strong()
                                        .size(13.0)
                                        .color(text_color),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} · 状态：{}",
                                        item.path,
                                        item.status.label()
                                    ))
                                    .size(11.0)
                                    .color(dim),
                                );
                                if let Some(err) = &item.error {
                                    ui.label(
                                        RichText::new(err)
                                            .size(11.0)
                                            .color(Color32::from_rgb(207, 116, 45)),
                                    );
                                }
                                ui.horizontal_wrapped(|ui| {
                                    let accept = egui::Button::new(
                                        RichText::new("接受这一篇")
                                            .size(11.0)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(accent)
                                    .stroke(Stroke::NONE);
                                    if ui
                                        .add_enabled(
                                            item.status == WorkspaceItemStatus::Pending,
                                            accept,
                                        )
                                        .clicked()
                                    {
                                        actions
                                            .push(WorkspaceReviewAction::Accept(item.id.clone()));
                                    }
                                    if ui
                                        .add_enabled(
                                            matches!(
                                                item.status,
                                                WorkspaceItemStatus::Pending
                                                    | WorkspaceItemStatus::Conflict
                                            ),
                                            egui::Button::new(RichText::new("拒绝").size(11.0)),
                                        )
                                        .clicked()
                                    {
                                        actions
                                            .push(WorkspaceReviewAction::Reject(item.id.clone()));
                                    }
                                    if ui
                                        .add_enabled(
                                            matches!(
                                                item.status,
                                                WorkspaceItemStatus::Pending
                                                    | WorkspaceItemStatus::Conflict
                                                    | WorkspaceItemStatus::Missing
                                            ),
                                            egui::Button::new(
                                                RichText::new("重新生成这一篇").size(11.0),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        actions.push(WorkspaceReviewAction::Regenerate(
                                            item.id.clone(),
                                        ));
                                    }
                                    if ui.button(RichText::new("定位").size(11.0)).clicked() {
                                        actions
                                            .push(WorkspaceReviewAction::Locate(item.id.clone()));
                                    }
                                });
                                ui.add_space(4.0);
                                if item.added_chars > 0
                                    || item.deleted_chars > 0
                                    || !item.diff.is_empty()
                                {
                                    egui::Frame::new()
                                        .fill(card_bg)
                                        .stroke(Stroke::new(1.0, border))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::same(6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            egui::ScrollArea::both()
                                                .id_salt("workspace_review_diff")
                                                .max_height(340.0)
                                                .show(ui, |ui| {
                                                    for line in &item.diff {
                                                        let (prefix, bg, fg) = match line.kind {
                                                            ProposalDiffKind::Removed => (
                                                                "-",
                                                                Color32::from_rgba_unmultiplied(
                                                                    220, 70, 70, 30,
                                                                ),
                                                                Color32::from_rgb(190, 60, 60),
                                                            ),
                                                            ProposalDiffKind::Added => (
                                                                "+",
                                                                Color32::from_rgba_unmultiplied(
                                                                    46, 160, 98, 30,
                                                                ),
                                                                Color32::from_rgb(36, 140, 82),
                                                            ),
                                                            ProposalDiffKind::Context => {
                                                                (" ", Color32::TRANSPARENT, dim)
                                                            }
                                                        };
                                                        egui::Frame::new()
                                                            .fill(bg)
                                                            .inner_margin(Margin::symmetric(4, 1))
                                                            .show(ui, |ui| {
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(format!(
                                                                            "{prefix} {}",
                                                                            line.text
                                                                        ))
                                                                        .monospace()
                                                                        .size(11.0)
                                                                        .color(fg),
                                                                    )
                                                                    .selectable(true)
                                                                    .wrap_mode(
                                                                        egui::TextWrapMode::Extend,
                                                                    ),
                                                                );
                                                            });
                                                    }
                                                });
                                        });
                                } else {
                                    ui.label(
                                        RichText::new("（该篇暂无可预览差异）")
                                            .size(11.0)
                                            .color(dim),
                                    );
                                }
                            } else {
                                ui.label(RichText::new("没有可审阅的文档").size(12.0).color(dim));
                            }
                        },
                    );
                });
            });
        if !open {
            self.workspace_review_open = false;
        }
        for action in actions {
            match action {
                WorkspaceReviewAction::Select(id) => {
                    self.workspace_review_selected = Some(id);
                }
                WorkspaceReviewAction::Toggle(id) => {
                    let _ = self.toggle_workspace_item_selected(&id);
                }
                WorkspaceReviewAction::Accept(id) => {
                    if let Err(err) = self.accept_workspace_item(&id, host) {
                        self.notice = Some(format!("应用失败：{err}"));
                    }
                    self.workspace_review_selected = Some(id);
                }
                WorkspaceReviewAction::Reject(id) => {
                    if let Err(err) = self.reject_workspace_item(&id) {
                        self.notice = Some(err);
                    }
                }
                WorkspaceReviewAction::Regenerate(id) => {
                    if let Err(err) = self.request_workspace_item_regenerate(&id) {
                        self.notice = Some(err);
                    }
                }
                WorkspaceReviewAction::Locate(id) => {
                    if let Err(err) = self.locate_workspace_item(&id, host) {
                        self.notice = Some(format!("定位失败：{err}"));
                    }
                }
                WorkspaceReviewAction::SelectAll => {
                    if let Some(g) = self
                        .workspace_groups
                        .iter_mut()
                        .find(|g| g.group_id == group.group_id)
                    {
                        for item in &mut g.items {
                            if item.status == WorkspaceItemStatus::Pending {
                                item.selected = true;
                            }
                        }
                    }
                }
                WorkspaceReviewAction::AcceptSelected => {
                    if let Err(err) = self.accept_selected_workspace_items(&group.group_id, host) {
                        self.notice = Some(err);
                    }
                }
                WorkspaceReviewAction::RejectAll => {
                    let ids: Vec<String> = self
                        .workspace_groups
                        .iter()
                        .find(|g| g.group_id == group.group_id)
                        .map(|g| {
                            g.items
                                .iter()
                                .filter(|it| {
                                    matches!(
                                        it.status,
                                        WorkspaceItemStatus::Pending
                                            | WorkspaceItemStatus::Conflict
                                    )
                                })
                                .map(|it| it.id.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    for id in ids {
                        let _ = self.reject_workspace_item(&id);
                    }
                }
                WorkspaceReviewAction::UndoAll => {
                    if let Err(err) = self.undo_workspace_group(&group.group_id, host) {
                        self.notice = Some(err);
                    }
                }
                WorkspaceReviewAction::Close => {
                    self.workspace_review_open = false;
                }
            }
        }
        // 选中项被移除或首次打开时回退到第一项。
        if self.workspace_review_selected.as_deref().is_none_or(|id| {
            self.active_workspace_group()
                .is_some_and(|g| !g.items.iter().any(|it| it.id == id))
        }) {
            self.workspace_review_selected = self
                .active_workspace_group()
                .and_then(|g| g.items.first().map(|it| it.id.clone()));
        }
    }
}
