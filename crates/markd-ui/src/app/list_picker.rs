//! 开始选项卡「列表」按钮的样式选择弹窗。
//!
//! 1:1 对齐参考页 `markdown-toolbar.html` 的 `listDlg()`：标题「列表样式」+ 副标题 +
//! 三分类分段页签（滑动高亮块）/「预设样式 · 当前：…」标题行 / 五列预览卡片 /
//! 底部说明 + 取消 + 应用样式。点卡片只选中，点「应用样式」才写入列表前缀。

use super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded,
    paint_vertical_gradient_rounded,
};
use super::*;
use crate::ast::{Block, marker_style};
use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use std::time::Duration;

const MODAL_ID: &str = "markd_list_picker_modal";
const MASK_ID: &str = "markd_list_picker_mask";
const MAX_W: f32 = 700.0;
const PAD_X: f32 = 24.0;
const PAD_TOP: f32 = 22.0;
const PAD_BOTTOM: f32 = 18.0;
const HEADER_H: f32 = 42.0;
const HEADER_MB: f32 = 16.0;
const TABS_H: f32 = 52.0;
const TABS_MB: f32 = 18.0;
const HEAD_H: f32 = 16.0;
const HEAD_MT: f32 = 2.0;
const HEAD_MB: f32 = 11.0;
const CARD_H: f32 = 104.0;
const GRID_GAP: f32 = 10.0;
const GRID_COLS: usize = 5;
const TICK_MS: f32 = 0.20;
const TAB_MS: f64 = 0.30;
const OPEN_MS: f64 = 0.28;
const FADE_MS: f64 = 0.26;
/// CSS `cubic-bezier(.34,1.4,.64,1)`：页签滑块 / 弹窗入场。
const EASE_SPRING: (f32, f32, f32, f32) = (0.34, 1.4, 0.64, 1.0);
/// CSS `cubic-bezier(.34,1.56,.64,1)`：选中角标弹入。
const EASE_TICK: (f32, f32, f32, f32) = (0.34, 1.56, 0.64, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListKind {
    Unordered,
    Ordered,
    Task,
}

impl ListKind {
    fn index(self) -> usize {
        match self {
            ListKind::Unordered => 0,
            ListKind::Ordered => 1,
            ListKind::Task => 2,
        }
    }

    fn label(self) -> &'static str {
        match self {
            ListKind::Unordered => "无序列表",
            ListKind::Ordered => "有序列表",
            ListKind::Task => "任务列表",
        }
    }

    fn head_title(self) -> &'static str {
        match self {
            ListKind::Unordered => "预设样式",
            ListKind::Ordered => "编号样式",
            ListKind::Task => "任务列表样式",
        }
    }
}

struct ListOption {
    id: &'static str,
    name: &'static str,
    default: bool,
}

const UNORDERED_OPTIONS: &[ListOption] = &[
    ListOption {
        id: "none",
        name: "无标记",
        default: false,
    },
    ListOption {
        id: "disc",
        name: "圆点",
        default: true,
    },
    ListOption {
        id: "square",
        name: "方块",
        default: false,
    },
    ListOption {
        id: "diamond",
        name: "菱形",
        default: false,
    },
    ListOption {
        id: "grid",
        name: "点阵",
        default: false,
    },
    ListOption {
        id: "triangle",
        name: "三角",
        default: false,
    },
    ListOption {
        id: "check",
        name: "对勾",
        default: false,
    },
    ListOption {
        id: "star",
        name: "星标",
        default: false,
    },
    ListOption {
        id: "heart",
        name: "心形",
        default: false,
    },
    ListOption {
        id: "pin",
        name: "定位",
        default: false,
    },
];

const ORDERED_OPTIONS: &[ListOption] = &[
    ListOption {
        id: "none",
        name: "无编号",
        default: false,
    },
    ListOption {
        id: "cn",
        name: "中文数字",
        default: false,
    },
    ListOption {
        id: "cnParen",
        name: "中文括号",
        default: false,
    },
    ListOption {
        id: "decimal",
        name: "阿拉伯数字",
        default: true,
    },
    ListOption {
        id: "paren",
        name: "括号数字",
        default: false,
    },
    ListOption {
        id: "circle",
        name: "圈号",
        default: false,
    },
    ListOption {
        id: "decimalParen",
        name: "数字括号",
        default: false,
    },
    ListOption {
        id: "upperAlpha",
        name: "大写字母",
        default: false,
    },
    ListOption {
        id: "lowerAlpha",
        name: "小写字母",
        default: false,
    },
];

const TASK_OPTIONS: &[ListOption] = &[
    ListOption {
        id: "check",
        name: "经典勾选",
        default: true,
    },
    ListOption {
        id: "square",
        name: "方框",
        default: false,
    },
    ListOption {
        id: "circle",
        name: "圆形",
        default: false,
    },
    ListOption {
        id: "diamond",
        name: "菱形",
        default: false,
    },
    ListOption {
        id: "solid",
        name: "实心",
        default: false,
    },
    ListOption {
        id: "dot",
        name: "圆点",
        default: false,
    },
    ListOption {
        id: "check2",
        name: "轻盈对勾",
        default: false,
    },
    ListOption {
        id: "star",
        name: "星标",
        default: false,
    },
    ListOption {
        id: "heart",
        name: "喜欢",
        default: false,
    },
    ListOption {
        id: "pin",
        name: "定位",
        default: false,
    },
];

fn options_for(kind: ListKind) -> &'static [ListOption] {
    match kind {
        ListKind::Unordered => UNORDERED_OPTIONS,
        ListKind::Ordered => ORDERED_OPTIONS,
        ListKind::Task => TASK_OPTIONS,
    }
}

fn default_choice(kind: ListKind) -> &'static str {
    options_for(kind)
        .iter()
        .find(|o| o.default)
        .map(|o| o.id)
        .unwrap_or("disc")
}

fn option_for(kind: ListKind, id: &str) -> &'static ListOption {
    let opts = options_for(kind);
    opts.iter()
        .find(|o| o.id == id)
        .unwrap_or_else(|| opts.iter().find(|o| o.default).unwrap_or(&opts[0]))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ListChoices {
    unordered: &'static str,
    ordered: &'static str,
    task: &'static str,
}

impl Default for ListChoices {
    fn default() -> Self {
        Self {
            unordered: "disc",
            ordered: "decimal",
            task: "check",
        }
    }
}

impl ListChoices {
    fn get(&self, kind: ListKind) -> &'static str {
        match kind {
            ListKind::Unordered => self.unordered,
            ListKind::Ordered => self.ordered,
            ListKind::Task => self.task,
        }
    }

    fn set(&mut self, kind: ListKind, id: &'static str) {
        match kind {
            ListKind::Unordered => self.unordered = id,
            ListKind::Ordered => self.ordered = id,
            ListKind::Task => self.task = id,
        }
    }
}

/// 列表样式弹窗的持久状态（跨开关保留三类各自选中的样式，与参考页 `listChoice` 一致）。
pub(super) struct ListPickerState {
    pub(super) open: bool,
    kind: ListKind,
    /// 头部图标在打开时按当前列表类型确定，切换页签不换头部图标（参考页行为）。
    icon_kind: ListKind,
    choices: ListChoices,
    opened_at: f64,
    glider_from: f32,
    glider_to: f32,
    glider_start: f64,
}

impl Default for ListPickerState {
    fn default() -> Self {
        Self {
            open: false,
            kind: ListKind::Unordered,
            icon_kind: ListKind::Unordered,
            choices: ListChoices::default(),
            opened_at: 0.0,
            glider_from: 0.0,
            glider_to: 0.0,
            glider_start: 0.0,
        }
    }
}

impl ListPickerState {
    pub(super) fn open_at(&mut self, now: f64, detected: Option<(ListKind, &'static str)>) {
        let (kind, choice) = match detected {
            Some((k, c)) => (k, c),
            None => (ListKind::Unordered, default_choice(ListKind::Unordered)),
        };
        self.kind = kind;
        self.icon_kind = kind;
        self.choices.set(kind, choice);
        self.open = true;
        self.opened_at = now;
        let idx = kind.index() as f32;
        self.glider_from = idx;
        self.glider_to = idx;
        self.glider_start = now;
    }

    fn glider_pos(&self, now: f64) -> f32 {
        let p = ((now - self.glider_start) / TAB_MS).clamp(0.0, 1.0) as f32;
        let e = crate::editor::cubic_bezier_ease(p, EASE_SPRING);
        self.glider_from + (self.glider_to - self.glider_from) * e
    }

    fn start_tab_slide(&mut self, now: f64, target: ListKind) {
        let from = self.glider_pos(now);
        let to = target.index() as f32;
        self.kind = target;
        self.glider_from = from;
        self.glider_to = to;
        self.glider_start = now;
    }
}

/// 点「应用样式」时交给调用方的列表前缀。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ListPick {
    pub prefix: String,
    pub label: &'static str,
}

pub(super) enum ListPickerOutcome {
    None,
    Cancel,
    Apply(ListPick),
}

fn prefix_for(kind: ListKind, id: &str) -> String {
    match (kind, id) {
        (ListKind::Unordered, "none") | (ListKind::Ordered, "none") => String::new(),
        (ListKind::Unordered, "disc") => "- ".to_string(),
        (ListKind::Unordered, other) => format!("-:{other} "),
        (ListKind::Ordered, "decimal") => "1. ".to_string(),
        (ListKind::Ordered, "cn") => "1.:cn ".to_string(),
        (ListKind::Ordered, "cnParen") => "1.:cn-paren ".to_string(),
        (ListKind::Ordered, "paren") => "1.:ar-paren ".to_string(),
        (ListKind::Ordered, "circle") => "1.:circled ".to_string(),
        (ListKind::Ordered, "decimalParen") => "1.:ar-rparen ".to_string(),
        (ListKind::Ordered, "upperAlpha") => "1.:alpha-upper ".to_string(),
        (ListKind::Ordered, "lowerAlpha") => "1.:alpha-lower ".to_string(),
        (ListKind::Ordered, _) => "1. ".to_string(),
        (ListKind::Task, "check") => "- [ ] ".to_string(),
        (ListKind::Task, "square") => "- [ ]:square-outline ".to_string(),
        (ListKind::Task, "circle") => "- [ ]:circle ".to_string(),
        (ListKind::Task, "diamond") => "- [ ]:diamond-outline ".to_string(),
        (ListKind::Task, "solid") => "- [ ]:square ".to_string(),
        (ListKind::Task, "dot") => "- [ ]:dot ".to_string(),
        (ListKind::Task, other) => format!("- [ ]:{other} "),
    }
}

fn make_pick(kind: ListKind, id: &'static str) -> ListPick {
    ListPick {
        prefix: prefix_for(kind, id),
        label: option_for(kind, id).name,
    }
}

/// 从活动块读取当前列表类型与样式，供弹窗打开时定位页签 / 选中卡片。
pub(super) fn detect_current_list(
    doc: &Document,
    active: usize,
) -> Option<(ListKind, &'static str)> {
    let Some(Block::List { items, .. }) = doc.blocks.get(active) else {
        return None;
    };
    let item = items.first()?;
    let style = marker_style(&item.marker).unwrap_or("");
    if item.checked.is_some() {
        let choice = match style {
            "" | "checkbox" => "check",
            "square-outline" => "square",
            "circle" => "circle",
            "diamond-outline" => "diamond",
            "square" => "solid",
            "disc" | "dot" => "dot",
            "check" | "check2" => "check2",
            "star" => "star",
            "heart" => "heart",
            "pin" => "pin",
            _ => "check",
        };
        return Some((ListKind::Task, choice));
    }
    let digits = item
        .marker
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if digits > 0 && matches!(item.marker.as_bytes().get(digits), Some(b'.' | b')')) {
        let choice = match style {
            "" | "default" => "decimal",
            "cn" => "cn",
            "cn-paren" => "cnParen",
            "ar-paren" => "paren",
            "circled" => "circle",
            "ar-rparen" => "decimalParen",
            "alpha-upper" => "upperAlpha",
            "alpha-lower" => "lowerAlpha",
            _ => "decimal",
        };
        return Some((ListKind::Ordered, choice));
    }
    let choice = match style {
        "" | "disc" => "disc",
        "square" => "square",
        "diamond" => "diamond",
        "grid" | "diamond-dots" => "grid",
        "triangle" | "arrow" => "triangle",
        "check" => "check",
        "star" | "star-outline" => "star",
        "heart" => "heart",
        "pin" => "pin",
        _ => "disc",
    };
    Some((ListKind::Unordered, choice))
}

// ---------------------------------------------------------------------------
// 调色板（与参考页 CSS 变量一一对应，数值与插入图片 / 元数据弹窗保持一致）
// ---------------------------------------------------------------------------

struct LsPalette {
    card: Color32,
    card_border: Color32,
    line: Color32,
    line_strong: Color32,
    pill: Color32,
    pill_line: Color32,
    hover_bg: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    primary2: Color32,
    glow: Color32,
    mask: Color32,
    dark: bool,
}

impl LsPalette {
    fn new(dark: bool) -> Self {
        let rgba = Color32::from_rgba_unmultiplied;
        if dark {
            Self {
                card: rgba(22, 28, 47, 255),
                card_border: rgba(255, 255, 255, 33),
                line: rgba(255, 255, 255, 18),
                line_strong: rgba(255, 255, 255, 33),
                pill: rgba(255, 255, 255, 15),
                pill_line: rgba(255, 255, 255, 26),
                hover_bg: rgba(35, 43, 70, 255),
                ink: rgba(231, 235, 245, 255),
                ink_soft: rgba(170, 180, 204, 255),
                muted: rgba(107, 119, 150, 255),
                primary: rgba(139, 147, 255, 255),
                primary2: rgba(167, 139, 250, 255),
                glow: rgba(139, 147, 255, 71),
                mask: rgba(4, 6, 16, 158),
                dark: true,
            }
        } else {
            Self {
                card: rgba(255, 255, 255, 255),
                card_border: rgba(20, 30, 60, 31),
                line: rgba(20, 30, 60, 18),
                line_strong: rgba(20, 30, 60, 31),
                pill: rgba(239, 242, 249, 255),
                pill_line: rgba(20, 30, 60, 23),
                hover_bg: rgba(255, 255, 255, 255),
                ink: rgba(27, 34, 51, 255),
                ink_soft: rgba(90, 100, 120, 255),
                muted: rgba(154, 163, 184, 255),
                primary: rgba(99, 102, 241, 255),
                primary2: rgba(139, 92, 246, 255),
                glow: rgba(99, 102, 241, 46),
                mask: rgba(16, 22, 48, 92),
                dark: false,
            }
        }
    }

    fn rgba(&self, c: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
    }

    fn alpha(c: Color32, t: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(
            c.r(),
            c.g(),
            c.b(),
            (c.a() as f32 * t.clamp(0.0, 1.0)) as u8,
        )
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
}

fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
}

fn soft_shadow(
    painter: &egui::Painter,
    rect: Rect,
    radius: u8,
    color: Color32,
    offset_y: f32,
    blur: f32,
) {
    if color.a() == 0 {
        return;
    }
    let mut shape = egui::epaint::RectShape::filled(
        rect.translate(Vec2::new(0.0, offset_y)),
        CornerRadius::same(radius),
        color,
    );
    shape.blur_width = blur;
    painter.add(egui::Shape::Rect(shape));
}

// ---------------------------------------------------------------------------
// 图标与列表标记的矢量绘制
// ---------------------------------------------------------------------------

fn paint_tab_icon(painter: &egui::Painter, rect: Rect, color: Color32, kind: ListKind) {
    let s = rect.width().min(rect.height()) / 24.0;
    let c = rect.center();
    let p = |x: f32, y: f32| Pos2::new(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s);
    let stroke = Stroke::new((2.0 * s).max(1.0), color);
    match kind {
        ListKind::Unordered => {
            for y in [6.0, 12.0, 18.0] {
                painter.line_segment([p(9.0, y), p(20.0, y)], stroke);
                painter.circle_filled(p(4.5, y), 1.2 * s, color);
            }
        }
        ListKind::Ordered => {
            for y in [6.0, 12.0, 18.0] {
                painter.line_segment([p(10.0, y), p(21.0, y)], stroke);
            }
            // M4 6h1v4 M4 10h2 M6 16H4l2-2v4
            painter.add(egui::Shape::line(
                vec![p(4.0, 6.0), p(5.0, 6.0), p(5.0, 10.0)],
                stroke,
            ));
            painter.line_segment([p(4.0, 10.0), p(6.0, 10.0)], stroke);
            painter.add(egui::Shape::line(
                vec![p(6.0, 16.0), p(4.0, 16.0), p(6.0, 14.0), p(6.0, 18.0)],
                stroke,
            ));
        }
        ListKind::Task => {
            let r = Rect::from_min_max(p(3.0, 3.0), p(21.0, 21.0));
            painter.rect_stroke(
                r,
                CornerRadius::same((4.0 * s).round().max(1.0) as u8),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(egui::Shape::line(
                vec![p(8.0, 12.0), p(11.0, 15.0), p(16.0, 9.0)],
                stroke,
            ));
        }
    }
}

fn diamond_points(c: Pos2, r: f32) -> Vec<Pos2> {
    vec![
        Pos2::new(c.x, c.y - r),
        Pos2::new(c.x + r, c.y),
        Pos2::new(c.x, c.y + r),
        Pos2::new(c.x - r, c.y),
    ]
}

fn star_points(c: Pos2, outer: f32, inner: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let r = if i % 2 == 0 { outer } else { inner };
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        pts.push(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r));
    }
    pts
}

fn paint_check_mark(painter: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let s = size / 9.0;
    let stroke = Stroke::new((1.25 * s).max(1.0), color);
    painter.line_segment(
        [
            c + Vec2::new(-3.2 * s, 0.1 * s),
            c + Vec2::new(-0.9 * s, 2.3 * s),
        ],
        stroke,
    );
    painter.line_segment(
        [
            c + Vec2::new(-0.9 * s, 2.3 * s),
            c + Vec2::new(3.7 * s, -2.6 * s),
        ],
        stroke,
    );
}

fn paint_heart_shape(painter: &egui::Painter, c: Pos2, color: Color32, filled: bool) {
    let stroke = Stroke::new(1.15, color);
    let a = c + Vec2::new(-1.75, -1.25);
    let b = c + Vec2::new(1.75, -1.25);
    if filled {
        painter.circle_filled(a, 1.9, color);
        painter.circle_filled(b, 1.9, color);
        painter.add(egui::Shape::convex_polygon(
            vec![
                c + Vec2::new(-3.45, -0.15),
                c + Vec2::new(3.45, -0.15),
                c + Vec2::new(0.0, 4.15),
            ],
            color,
            Stroke::NONE,
        ));
    } else {
        painter.circle_stroke(a, 1.85, stroke);
        painter.circle_stroke(b, 1.85, stroke);
        painter.line_segment([c + Vec2::new(-3.4, 0.0), c + Vec2::new(0.0, 4.15)], stroke);
        painter.line_segment([c + Vec2::new(3.4, 0.0), c + Vec2::new(0.0, 4.15)], stroke);
    }
}

fn paint_pin_shape(painter: &egui::Painter, c: Pos2, color: Color32) {
    painter.circle_filled(c + Vec2::new(0.0, -1.35), 2.35, color);
    painter.add(egui::Shape::convex_polygon(
        vec![
            c + Vec2::new(-2.0, 0.1),
            c + Vec2::new(2.0, 0.1),
            c + Vec2::new(0.0, 4.2),
        ],
        color,
        Stroke::NONE,
    ));
    painter.circle_filled(c + Vec2::new(0.0, -1.35), 0.85, Color32::WHITE);
}

fn paint_box_marker(
    painter: &egui::Painter,
    c: Pos2,
    size: f32,
    radius: f32,
    done: bool,
    color: Color32,
) {
    let box_rect = Rect::from_center_size(c, Vec2::splat(size));
    if done {
        painter.rect_filled(box_rect, CornerRadius::same(radius.round() as u8), color);
        paint_check_mark(painter, c, 4.4, Color32::WHITE);
    } else {
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(radius.round() as u8),
            Stroke::new(1.15, color),
            egui::StrokeKind::Outside,
        );
    }
}

fn paint_preview_marker(
    painter: &egui::Painter,
    c: Pos2,
    color: Color32,
    muted: Color32,
    kind: ListKind,
    id: &str,
    row: usize,
) {
    let stroke = Stroke::new(1.2, color);
    match kind {
        ListKind::Unordered => match id {
            "none" => {
                let s = Stroke::new(1.1, muted);
                painter.circle_stroke(c, 3.4, s);
                painter.line_segment([c + Vec2::new(-2.4, 2.4), c + Vec2::new(2.4, -2.4)], s);
            }
            "disc" => {
                painter.circle_filled(c, 2.0, color);
            }
            "square" => {
                painter.rect_filled(Rect::from_center_size(c, Vec2::splat(4.8)), 0.5, color);
            }
            "diamond" => {
                painter.add(egui::Shape::convex_polygon(
                    diamond_points(c, 3.2),
                    color,
                    Stroke::NONE,
                ));
            }
            "grid" => {
                for dy in [-2.7, 0.0, 2.7] {
                    for dx in [-1.75, 1.75] {
                        painter.circle_filled(c + Vec2::new(dx, dy), 0.85, color);
                    }
                }
            }
            "triangle" => {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        c + Vec2::new(3.3, 0.0),
                        c + Vec2::new(-2.4, -2.9),
                        c + Vec2::new(-2.4, 2.9),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
            "check" => paint_check_mark(painter, c, 8.6, color),
            "star" => {
                painter.add(egui::Shape::convex_polygon(
                    star_points(c, 3.9, 1.75),
                    color,
                    Stroke::NONE,
                ));
            }
            "heart" => paint_heart_shape(painter, c, color, true),
            "pin" => paint_pin_shape(painter, c, color),
            _ => {
                painter.circle_filled(c, 2.0, color);
            }
        },
        ListKind::Ordered => {
            if id != "none" {
                let cn = ["一", "二", "三"];
                let label = match id {
                    "cn" => format!("{}、", cn[row]),
                    "cnParen" => format!("（{}）", cn[row]),
                    "decimal" => format!("{}.", row + 1),
                    "paren" => format!("({})", row + 1),
                    "circle" => ["①", "②", "③"][row].to_string(),
                    "decimalParen" => format!("{})", row + 1),
                    "upperAlpha" => format!("{}.", ["A", "B", "C"][row]),
                    "lowerAlpha" => format!("{}.", ["a", "b", "c"][row]),
                    _ => String::new(),
                };
                painter.text(
                    c,
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(9.0),
                    color,
                );
            }
        }
        ListKind::Task => {
            let done = row == 0;
            match id {
                "check" => paint_box_marker(painter, c, 7.6, 2.0, done, color),
                "square" => paint_box_marker(painter, c, 7.2, 1.1, done, color),
                "circle" => {
                    painter.circle_stroke(c, 3.8, stroke);
                    if done {
                        painter.circle_filled(c, 1.8, color);
                    }
                }
                "diamond" => {
                    painter.add(egui::Shape::line(diamond_points(c, 4.1), stroke));
                    if done {
                        painter.add(egui::Shape::convex_polygon(
                            diamond_points(c, 1.8),
                            color,
                            Stroke::NONE,
                        ));
                    }
                }
                "solid" => {
                    let r = Rect::from_center_size(c, Vec2::splat(6.8));
                    if done {
                        painter.rect_filled(r, 0.8, color);
                    } else {
                        painter.rect_stroke(
                            r,
                            0.8,
                            Stroke::new(1.15, color),
                            egui::StrokeKind::Outside,
                        );
                    }
                }
                "dot" => {
                    if done {
                        painter.circle_filled(c, 2.7, color);
                    } else {
                        painter.circle_stroke(c, 3.6, stroke);
                    }
                }
                "check2" => paint_check_mark(painter, c, 8.8, color),
                "star" => {
                    let pts = star_points(c, 3.9, 1.75);
                    if done {
                        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
                    } else {
                        let mut pts = pts;
                        pts.push(pts[0]);
                        painter.add(egui::Shape::line(pts, stroke));
                    }
                }
                "heart" => paint_heart_shape(painter, c, color, done),
                "pin" => paint_pin_shape(painter, c, color),
                _ => paint_box_marker(painter, c, 7.6, 2.0, done, color),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 弹窗绘制
// ---------------------------------------------------------------------------

fn paint_close_x(painter: &egui::Painter, rect: Rect, pal: &LsPalette, hover: f32) {
    if hover > 0.001 {
        painter.rect_filled(
            rect,
            CornerRadius::same(9),
            pal.rgba(pal.pill, (pal.pill.a() as f32 * hover) as u8),
        );
    }
    let color = LsPalette::mix(pal.muted, pal.primary, hover);
    let c = rect.center();
    let r = 7.5;
    let s = Stroke::new(1.8, color);
    painter.line_segment(
        [
            c + Vec2::new(-r * 0.72, -r * 0.72),
            c + Vec2::new(r * 0.72, r * 0.72),
        ],
        s,
    );
    painter.line_segment(
        [
            c + Vec2::new(r * 0.72, -r * 0.72),
            c + Vec2::new(-r * 0.72, r * 0.72),
        ],
        s,
    );
}

fn paint_secondary_btn(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    pal: &LsPalette,
    hover: f32,
) {
    let border = LsPalette::mix(pal.card_border, pal.primary, hover);
    let color = LsPalette::mix(pal.ink_soft, pal.primary, hover);
    if hover > 0.001 {
        soft_shadow(
            painter,
            rect,
            11,
            LsPalette::alpha(pal.glow, hover),
            2.0,
            10.0,
        );
    }
    paint_crisp_rounded_fill(painter, rect, 11, pal.hover_bg);
    paint_crisp_rounded_stroke(painter, rect, 11, 1.0, border);
    let g = painter.layout_no_wrap(label.to_string(), FontId::proportional(12.5), color);
    painter.galley(
        Pos2::new(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        color,
    );
}

fn paint_primary_btn(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    pal: &LsPalette,
    hover: f32,
) {
    let alpha = (97.0 + 31.0 * hover) as u8;
    let shadow = Color32::from_rgba_unmultiplied(99, 102, 241, alpha);
    soft_shadow(
        painter,
        rect,
        11,
        shadow,
        8.0 + 2.0 * hover,
        18.0 + 4.0 * hover,
    );
    paint_gradient_rounded(painter, rect, 11, pal.primary, pal.primary2);
    let color = Color32::WHITE;
    let g = painter.layout_no_wrap(label.to_string(), FontId::proportional(12.5), color);
    painter.galley(
        Pos2::new(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        color,
    );
}

fn btn_width(painter: &egui::Painter, label: &str) -> f32 {
    let g = painter.layout_no_wrap(
        label.to_string(),
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    g.size().x + 36.0
}

fn paint_tick(painter: &egui::Painter, rect: Rect, pal: &LsPalette, t: f32) {
    if t <= 0.001 {
        return;
    }
    let e = crate::editor::cubic_bezier_ease(t.clamp(0.0, 1.0), EASE_TICK).clamp(0.0, 1.35);
    let scale = 0.5 + 0.5 * e;
    let opacity = t.clamp(0.0, 1.0);
    let center = Pos2::new(rect.right() - 15.0, rect.top() + 15.0);
    let size = 16.0 * scale;
    soft_shadow(
        painter,
        Rect::from_center_size(center, Vec2::splat(size)),
        (size * 0.5).round().max(1.0) as u8,
        LsPalette::alpha(pal.glow, opacity),
        3.0,
        8.0,
    );
    let tick_rect = Rect::from_center_size(center, Vec2::splat(size));
    paint_gradient_rounded(
        painter,
        tick_rect,
        (size * 0.5).round().max(1.0) as u8,
        LsPalette::alpha(pal.primary, opacity),
        LsPalette::alpha(pal.primary2, opacity),
    );
    // 参考页 tick SVG：viewBox 24，9×9，路径 M20 6 9 17l-5-5。
    let k = 9.0 * scale / 24.0;
    let map = |x: f32, y: f32| Pos2::new(center.x + (x - 12.0) * k, center.y + (y - 12.0) * k);
    let stroke = Stroke::new(
        (3.0 * k).max(1.0),
        LsPalette::alpha(Color32::WHITE, opacity),
    );
    painter.add(egui::Shape::line(
        vec![map(20.0, 6.0), map(9.0, 17.0), map(5.0, 12.0)],
        stroke,
    ));
}

/// 绘制列表样式弹窗并返回用户动作；`state.open` 由调用方在打开时置位。
pub(super) fn show_list_picker(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    state: &mut ListPickerState,
) -> ListPickerOutcome {
    let now = ctx.input(|i| i.time);
    let pal = LsPalette::new(theme.kind.is_dark());
    let screen = ctx.content_rect();

    let card_w = (screen.width() - 48.0).clamp(320.0, MAX_W);
    let content_w = card_w - PAD_X * 2.0;
    let kind = state.kind;
    let options = options_for(kind);
    let rows = options.len().div_ceil(GRID_COLS);
    let grid_h = rows as f32 * CARD_H + rows.saturating_sub(1) as f32 * GRID_GAP;
    let body_top = PAD_TOP + HEADER_H + HEADER_MB;
    let tabs_top = body_top;
    let head_top = tabs_top + TABS_H + TABS_MB + HEAD_MT;
    let grid_top = head_top + HEAD_H + HEAD_MB;
    let footer_top = grid_top + grid_h + 18.0;
    let buttons_top = footer_top + 1.0 + 14.0;
    let desired_h = buttons_top + 36.0 + PAD_BOTTOM;
    let visible_h = desired_h.min(screen.height() * 0.86);
    let card_pos = Pos2::new(
        screen.center().x - card_w * 0.5,
        screen.center().y - visible_h * 0.5,
    );
    let card_rect = Rect::from_min_size(card_pos, Vec2::new(card_w, visible_h));

    // 入场：opacity .26s + transform(.28s cubic-bezier(.34,1.4,.64,1))。
    let open_p = ((now - state.opened_at) / OPEN_MS).clamp(0.0, 1.0) as f32;
    let open_e = crate::editor::cubic_bezier_ease(open_p, EASE_SPRING);
    let scale = 0.965 + 0.035 * open_e;
    let dy = 16.0 * (1.0 - open_e);
    let fade = ((now - state.opened_at) / FADE_MS).clamp(0.0, 1.0) as f32;
    if open_p < 1.0 || fade < 1.0 {
        ctx.request_repaint_after(Duration::from_millis(8));
    }

    let mut outcome = ListPickerOutcome::None;
    let mut cancel_clicked = false;
    let mut apply_clicked = false;

    // 遮罩
    let press_origin = ctx.input(|i| i.pointer.press_origin());
    let mask = egui::Area::new(egui::Id::unique(MASK_ID))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, LsPalette::alpha(pal.mask, fade));
            resp.clicked()
        });
    if mask.inner && now - state.opened_at > 0.03 {
        let inside = press_origin.map(|p| card_rect.contains(p)).unwrap_or(false);
        if !inside {
            cancel_clicked = true;
        }
    }

    // 视觉缩放 + 平移（与参考页 .md-box 入场一致），同时作用于绘制与命中测试。
    let layer_id = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(MODAL_ID));
    let cx = card_rect.center().x;
    let cy = card_rect.center().y;
    let transform = egui::emath::TSTransform {
        scaling: scale,
        translation: Vec2::new(cx * (1.0 - scale), cy * (1.0 - scale) + dy),
    };
    if (scale - 1.0).abs() > 1e-4 || dy.abs() > 1e-4 {
        ctx.set_transform_layer(layer_id, transform);
    } else {
        ctx.set_transform_layer(layer_id, egui::emath::TSTransform::IDENTITY);
    }

    let shadow = if pal.dark {
        egui::epaint::Shadow {
            offset: [0, 36],
            blur: 90,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
        }
    } else {
        egui::epaint::Shadow {
            offset: [0, 32],
            blur: 84,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(30, 40, 100, 68),
        }
    };

    egui::Area::new(egui::Id::unique(MODAL_ID))
        .order(egui::Order::Foreground)
        .fixed_pos(card_pos)
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
            let frame = egui::Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(1.0, pal.card_border))
                .corner_radius(20.0)
                .inner_margin(Margin::same(0))
                .shadow(shadow);
            frame.show(ui, |ui| {
                ui.set_min_size(Vec2::new(card_w, visible_h));
                ui.set_max_size(Vec2::new(card_w, visible_h));
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                egui::ScrollArea::vertical()
                    .id_salt("markd_list_picker_scroll")
                    .max_height(visible_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        let (card, _) =
                            ui.allocate_exact_size(Vec2::new(card_w, desired_h), Sense::hover());
                        let p = ui.painter().clone();

                        // ---------- 头部：渐变图标 + 标题 + 副标题 + 关闭 ----------
                        let icon_rect = Rect::from_min_size(
                            Pos2::new(card.left() + PAD_X, card.top() + PAD_TOP),
                            Vec2::splat(38.0),
                        );
                        soft_shadow(
                            &p,
                            icon_rect,
                            12,
                            LsPalette::alpha(pal.glow, 0.85),
                            8.0,
                            16.0,
                        );
                        paint_gradient_rounded(&p, icon_rect, 12, pal.primary, pal.primary2);
                        paint_tab_icon(
                            &p,
                            Rect::from_center_size(icon_rect.center(), Vec2::splat(19.0)),
                            Color32::WHITE,
                            state.icon_kind,
                        );
                        let title_pos = Pos2::new(icon_rect.right() + 12.0, card.top() + PAD_TOP);
                        p.text(title_pos, Align2::LEFT_TOP, "列表样式", bold(16.0), pal.ink);
                        p.text(
                            Pos2::new(title_pos.x, title_pos.y + 22.0),
                            Align2::LEFT_TOP,
                            "为无序、有序和任务列表选择更清晰的视觉样式。",
                            FontId::proportional(12.0),
                            pal.muted,
                        );
                        let close_rect = Rect::from_min_size(
                            Pos2::new(card.right() - 14.0 - 30.0, card.top() + 14.0),
                            Vec2::splat(30.0),
                        );
                        let close_resp = ui
                            .interact(
                                close_rect,
                                egui::Id::unique("markd_list_picker_close"),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let close_hov = ctx.animate_bool_with_time(
                            egui::Id::unique("markd_list_picker_close_hov"),
                            close_resp.hovered(),
                            0.18,
                        );
                        if close_hov > 0.0 && close_hov < 1.0 {
                            ctx.request_repaint_after(Duration::from_millis(8));
                        }
                        paint_close_x(&p, close_rect, &pal, close_hov);
                        if close_resp.clicked() {
                            cancel_clicked = true;
                        }

                        // ---------- 页签：分段轨道 + 滑动高亮块 ----------
                        let track_rect = Rect::from_min_size(
                            Pos2::new(card.left() + PAD_X, card.top() + tabs_top),
                            Vec2::new(content_w, TABS_H),
                        );
                        paint_crisp_rounded_fill(&p, track_rect, 16, pal.pill);
                        paint_crisp_rounded_stroke(&p, track_rect, 16, 1.0, pal.pill_line);
                        let tab_w = (track_rect.width() - 2.0 - 10.0 - 8.0) / 3.0;
                        let tab_top = track_rect.top() + 1.0 + 5.0;
                        let glider_x = state.glider_pos(now);
                        let glider_left = track_rect.left() + 1.0 + 5.0 + glider_x * (tab_w + 4.0);
                        let glider_rect = Rect::from_min_size(
                            Pos2::new(glider_left, tab_top),
                            Vec2::new(tab_w, 40.0),
                        );
                        soft_shadow(
                            &p,
                            glider_rect,
                            12,
                            Color32::from_rgba_unmultiplied(40, 52, 110, 31),
                            3.0,
                            12.0,
                        );
                        paint_crisp_rounded_fill(&p, glider_rect, 12, pal.hover_bg);
                        paint_crisp_rounded_stroke(&p, glider_rect, 12, 1.0, pal.pill_line);
                        if (glider_x - state.glider_to).abs() > 0.001 {
                            ctx.request_repaint_after(Duration::from_millis(8));
                        }
                        for (i, k) in [ListKind::Unordered, ListKind::Ordered, ListKind::Task]
                            .into_iter()
                            .enumerate()
                        {
                            let tab_rect = Rect::from_min_size(
                                Pos2::new(
                                    track_rect.left() + 1.0 + 5.0 + i as f32 * (tab_w + 4.0),
                                    tab_top,
                                ),
                                Vec2::new(tab_w, 40.0),
                            );
                            let id = egui::Id::unique(("markd_list_picker_tab", i));
                            let resp = ui
                                .interact(tab_rect, id, Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let active = k == kind;
                            let on_t = ctx.animate_bool_with_time(id.with("on"), active, 0.20);
                            let hov_t =
                                ctx.animate_bool_with_time(id.with("hov"), resp.hovered(), 0.20);
                            if (on_t > 0.0 && on_t < 1.0) || (hov_t > 0.0 && hov_t < 1.0) {
                                ctx.request_repaint_after(Duration::from_millis(8));
                            }
                            let color = LsPalette::mix(pal.ink_soft, pal.primary, on_t.max(hov_t));
                            let label_font = bold(13.0);
                            let text_w = p
                                .layout_no_wrap(k.label().to_string(), label_font.clone(), color)
                                .size()
                                .x;
                            let total_w = 16.0 + 8.0 + text_w;
                            let start_x = tab_rect.center().x - total_w * 0.5;
                            paint_tab_icon(
                                &p,
                                Rect::from_center_size(
                                    Pos2::new(start_x + 8.0, tab_rect.center().y),
                                    Vec2::splat(16.0),
                                ),
                                color,
                                k,
                            );
                            let g = p.layout_no_wrap(k.label().to_string(), label_font, color);
                            p.galley(
                                Pos2::new(start_x + 24.0, tab_rect.center().y - g.size().y * 0.5),
                                g,
                                color,
                            );
                            if resp.clicked() && !active {
                                state.start_tab_slide(now, k);
                                ctx.request_repaint();
                            }
                        }

                        // ---------- 标题行：「预设样式 / 编号样式 / 任务列表样式」 + 当前：xxx ----------
                        let head_y = card.top() + head_top + HEAD_H * 0.5;
                        p.text(
                            Pos2::new(card.left() + PAD_X, head_y),
                            Align2::LEFT_CENTER,
                            kind.head_title(),
                            bold(13.0),
                            pal.ink,
                        );
                        let current_name = option_for(kind, state.choices.get(kind)).name;
                        p.text(
                            Pos2::new(card.right() - PAD_X, head_y),
                            Align2::RIGHT_CENTER,
                            format!("当前：{current_name}"),
                            FontId::proportional(11.5),
                            pal.muted,
                        );

                        // ---------- 样式卡片：5 列网格 ----------
                        let col_w =
                            (content_w - (GRID_COLS - 1) as f32 * GRID_GAP) / GRID_COLS as f32;
                        let selected_id = state.choices.get(kind);
                        let mut new_choice: Option<&'static str> = None;
                        for (idx, opt) in options.iter().enumerate() {
                            let col = idx % GRID_COLS;
                            let row = idx / GRID_COLS;
                            let base_rect = Rect::from_min_size(
                                Pos2::new(
                                    card.left() + PAD_X + col as f32 * (col_w + GRID_GAP),
                                    card.top() + grid_top + row as f32 * (CARD_H + GRID_GAP),
                                ),
                                Vec2::new(col_w, CARD_H),
                            );
                            let id =
                                egui::Id::unique(("markd_list_picker_card", kind.index(), opt.id));
                            let resp = ui
                                .interact(base_rect, id, Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let selected = opt.id == selected_id;
                            let hov_t =
                                ctx.animate_bool_with_time(id.with("hov"), resp.hovered(), 0.18);
                            let tick_t =
                                ctx.animate_bool_with_time(id.with("tick"), selected, TICK_MS);
                            if (hov_t > 0.0 && hov_t < 1.0) || (tick_t > 0.0 && tick_t < 1.0) {
                                ctx.request_repaint_after(Duration::from_millis(8));
                            }
                            let lift = 2.0 * hov_t;
                            let rect = base_rect.translate(Vec2::new(0.0, -lift));

                            // 选中光晕 + 卡片阴影
                            if tick_t > 0.001 {
                                p.rect_filled(
                                    rect.expand(3.0),
                                    CornerRadius::same(18),
                                    LsPalette::alpha(pal.glow, tick_t.min(1.0)),
                                );
                            }
                            if !selected && hov_t > 0.001 {
                                soft_shadow(
                                    &p,
                                    rect,
                                    15,
                                    LsPalette::alpha(Color32::from_rgb(40, 52, 110), 0.45 * hov_t),
                                    10.0,
                                    24.0,
                                );
                            }
                            if selected && tick_t > 0.001 {
                                soft_shadow(
                                    &p,
                                    rect,
                                    15,
                                    LsPalette::alpha(pal.primary, 0.55 * tick_t),
                                    14.0,
                                    28.0,
                                );
                            }

                            // 卡片底：linear-gradient(180deg, hover-bg, pill)
                            paint_vertical_gradient_rounded(&p, rect, 15, pal.hover_bg, pal.pill);
                            let border = if selected {
                                if pal.dark {
                                    Color32::from_rgba_unmultiplied(139, 147, 255, 158)
                                } else {
                                    Color32::from_rgba_unmultiplied(99, 102, 241, 140)
                                }
                            } else if hov_t > 0.001 {
                                LsPalette::mix(
                                    pal.line,
                                    LsPalette::mix(pal.primary, pal.line_strong, 0.34),
                                    hov_t,
                                )
                            } else {
                                pal.line
                            };
                            paint_crisp_rounded_stroke(&p, rect, 15, 1.0, border);

                            // 三行预览：标记 + 细横线
                            let row_w = rect.width() - 20.0;
                            let marker_x = rect.left() + 10.0 + 7.5;
                            let line_x0 = rect.left() + 10.0 + 15.0 + 7.0;
                            for r in 0..3 {
                                let cy = rect.top() + 12.0 + 4.5 + r as f32 * 16.0;
                                let c = Pos2::new(marker_x, cy);
                                paint_preview_marker(
                                    &p,
                                    c,
                                    pal.primary,
                                    pal.muted,
                                    kind,
                                    opt.id,
                                    r,
                                );
                                let pct = [0.86, 0.72, 0.56][r];
                                let avail = (rect.right() - 10.0 - line_x0).max(0.0);
                                let w = (row_w * pct).min(avail).max(0.0);
                                if w > 1.0 {
                                    paint_crisp_rounded_fill(
                                        &p,
                                        Rect::from_min_size(
                                            Pos2::new(line_x0, cy - 1.25),
                                            Vec2::new(w, 2.5),
                                        ),
                                        2,
                                        LsPalette::alpha(pal.muted, 0.30),
                                    );
                                }
                            }

                            // 卡片标题 + 默认圆点
                            let name_color = if selected { pal.primary } else { pal.muted };
                            let name_font = bold(10.5);
                            let name_w = p
                                .layout_no_wrap(opt.name.to_string(), name_font.clone(), name_color)
                                .size()
                                .x;
                            let extra = if opt.default { 10.0 } else { 0.0 };
                            let total = name_w + extra;
                            let start_x = rect.center().x - total * 0.5;
                            let name_y = rect.bottom() - 14.5;
                            let g = p.layout_no_wrap(opt.name.to_string(), name_font, name_color);
                            p.galley(Pos2::new(start_x, name_y - g.size().y * 0.5), g, name_color);
                            if opt.default {
                                let dc = Pos2::new(start_x + name_w + 5.0 + 2.5, name_y);
                                p.circle_filled(dc, 5.5, pal.glow);
                                paint_gradient_rounded(
                                    &p,
                                    Rect::from_center_size(dc, Vec2::splat(5.0)),
                                    3,
                                    pal.primary,
                                    pal.primary2,
                                );
                            }

                            // 右上角选中对勾
                            paint_tick(&p, rect, &pal, tick_t);

                            if resp.clicked() {
                                new_choice = Some(opt.id);
                            }
                        }
                        if let Some(id) = new_choice {
                            state.choices.set(kind, id);
                            ctx.request_repaint();
                        }

                        // ---------- 底部：说明 + 取消 + 应用样式 ----------
                        let footer_y = card.top() + footer_top;
                        p.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(card.left() + PAD_X, footer_y),
                                Vec2::new(content_w, 1.0),
                            ),
                            0.0,
                            pal.line,
                        );
                        let btn_top = card.top() + buttons_top;
                        let btn_h = 36.0;
                        let apply_label = "应用样式";
                        let cancel_label = "取消";
                        let apply_w = btn_width(&p, apply_label);
                        let cancel_w = btn_width(&p, cancel_label);
                        let apply_rect = Rect::from_min_size(
                            Pos2::new(card.right() - PAD_X - apply_w, btn_top),
                            Vec2::new(apply_w, btn_h),
                        );
                        let cancel_rect = Rect::from_min_size(
                            Pos2::new(apply_rect.left() - 10.0 - cancel_w, btn_top),
                            Vec2::new(cancel_w, btn_h),
                        );
                        p.text(
                            Pos2::new(card.left() + PAD_X, btn_top + btn_h * 0.5),
                            Align2::LEFT_CENTER,
                            "应用到当前列表；未选中列表时，会在光标处创建新列表。",
                            FontId::proportional(11.0),
                            pal.muted,
                        );

                        let cancel_resp = ui
                            .interact(
                                cancel_rect,
                                egui::Id::unique("markd_list_picker_cancel"),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let cancel_hov = ctx.animate_bool_with_time(
                            egui::Id::unique("markd_list_picker_cancel_hov"),
                            cancel_resp.hovered(),
                            0.18,
                        );
                        if cancel_hov > 0.0 && cancel_hov < 1.0 {
                            ctx.request_repaint_after(Duration::from_millis(8));
                        }
                        let cancel_draw = if cancel_resp.is_pointer_button_down_on() {
                            cancel_rect
                                .translate(Vec2::new(0.0, -cancel_hov))
                                .shrink2(Vec2::splat(0.02 * cancel_rect.width()))
                        } else {
                            cancel_rect.translate(Vec2::new(0.0, -cancel_hov))
                        };
                        paint_secondary_btn(&p, cancel_draw, cancel_label, &pal, cancel_hov);
                        if cancel_resp.clicked() {
                            cancel_clicked = true;
                        }

                        let apply_resp = ui
                            .interact(
                                apply_rect,
                                egui::Id::unique("markd_list_picker_apply"),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let apply_hov = ctx.animate_bool_with_time(
                            egui::Id::unique("markd_list_picker_apply_hov"),
                            apply_resp.hovered(),
                            0.18,
                        );
                        if apply_hov > 0.0 && apply_hov < 1.0 {
                            ctx.request_repaint_after(Duration::from_millis(8));
                        }
                        let apply_draw = if apply_resp.is_pointer_button_down_on() {
                            apply_rect
                                .translate(Vec2::new(0.0, -apply_hov))
                                .shrink2(Vec2::splat(0.02 * apply_rect.width()))
                        } else {
                            apply_rect.translate(Vec2::new(0.0, -apply_hov))
                        };
                        paint_primary_btn(&p, apply_draw, apply_label, &pal, apply_hov);
                        if apply_resp.clicked() {
                            apply_clicked = true;
                        }
                    });
            });
        });

    if cancel_clicked {
        outcome = ListPickerOutcome::Cancel;
    } else if apply_clicked || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        let id = state.choices.get(state.kind);
        outcome = ListPickerOutcome::Apply(make_pick(state.kind, id));
    } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        outcome = ListPickerOutcome::Cancel;
    }
    outcome
}

impl MarkdApp {
    /// 工具条「列表」按钮：按当前块判断页签与样式后打开列表样式弹窗。
    pub(super) fn open_list_picker(&mut self, ctx: &egui::Context) {
        if self.readonly_blocks_edit() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let detected = detect_current_list(&self.doc, self.editor.active);
        self.list_picker.open_at(now, detected);
        ctx.request_repaint();
    }

    /// 每帧绘制列表样式弹窗；点「应用样式」后才写入列表前缀。
    pub(super) fn list_picker_dialog(&mut self, ctx: &egui::Context) {
        if !self.list_picker.open {
            return;
        }
        match show_list_picker(ctx, &self.theme, &mut self.list_picker) {
            ListPickerOutcome::None => {}
            ListPickerOutcome::Cancel => {
                self.list_picker.open = false;
            }
            ListPickerOutcome::Apply(pick) => {
                self.list_picker.open = false;
                if self.readonly_blocks_edit() {
                    return;
                }
                editor::apply_prefix(&mut self.doc, &mut self.editor, &pick.prefix);
                self.on_changed();
                self.status = if pick.prefix.is_empty() {
                    "已移除列表样式".to_string()
                } else {
                    "列表样式已应用".to_string()
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_list_options_and_prefixes() {
        assert_eq!(UNORDERED_OPTIONS.len(), 10);
        assert_eq!(ORDERED_OPTIONS.len(), 9);
        assert_eq!(TASK_OPTIONS.len(), 10);
        assert_eq!(UNORDERED_OPTIONS[0].name, "无标记");
        assert_eq!(UNORDERED_OPTIONS[1].name, "圆点");
        assert_eq!(ORDERED_OPTIONS[3].name, "阿拉伯数字");
        assert_eq!(TASK_OPTIONS[6].name, "轻盈对勾");
        assert!(UNORDERED_OPTIONS[1].default);
        assert!(ORDERED_OPTIONS[3].default);
        assert!(TASK_OPTIONS[0].default);

        let unordered: Vec<String> = UNORDERED_OPTIONS
            .iter()
            .map(|o| make_pick(ListKind::Unordered, o.id).prefix)
            .collect();
        assert_eq!(
            unordered,
            vec![
                "",
                "- ",
                "-:square ",
                "-:diamond ",
                "-:grid ",
                "-:triangle ",
                "-:check ",
                "-:star ",
                "-:heart ",
                "-:pin ",
            ]
        );
        let ordered: Vec<String> = ORDERED_OPTIONS
            .iter()
            .map(|o| make_pick(ListKind::Ordered, o.id).prefix)
            .collect();
        assert_eq!(
            ordered,
            vec![
                "",
                "1.:cn ",
                "1.:cn-paren ",
                "1. ",
                "1.:ar-paren ",
                "1.:circled ",
                "1.:ar-rparen ",
                "1.:alpha-upper ",
                "1.:alpha-lower ",
            ]
        );
        let task: Vec<String> = TASK_OPTIONS
            .iter()
            .map(|o| make_pick(ListKind::Task, o.id).prefix)
            .collect();
        assert_eq!(
            task,
            vec![
                "- [ ] ",
                "- [ ]:square-outline ",
                "- [ ]:circle ",
                "- [ ]:diamond-outline ",
                "- [ ]:square ",
                "- [ ]:dot ",
                "- [ ]:check2 ",
                "- [ ]:star ",
                "- [ ]:heart ",
                "- [ ]:pin ",
            ]
        );
    }

    #[test]
    fn detected_list_style_maps_back_to_ui_choice() {
        let doc = crate::document::Document::new(
            "-:grid 甲\n\n1.:alpha-upper 乙\n\n- [x]:heart 丙",
            None,
        );
        // 空行也是独立块，列表项分别落在 0 / 2 / 4。
        assert_eq!(
            detect_current_list(&doc, 0),
            Some((ListKind::Unordered, "grid"))
        );
        assert_eq!(
            detect_current_list(&doc, 2),
            Some((ListKind::Ordered, "upperAlpha"))
        );
        assert_eq!(
            detect_current_list(&doc, 4),
            Some((ListKind::Task, "heart"))
        );
    }
}
