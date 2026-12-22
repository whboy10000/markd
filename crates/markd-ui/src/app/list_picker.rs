//! 开始选项卡「列表」按钮的样式选择弹窗。
//!
//! 弹窗按无序列表 / 有序列表 / 任务列表三个分类展示预设样式卡片；
//! 每类第一项常用样式标记为默认；点选卡片会把具体样式 ID 写进列表标记
//!（如 `-:square` / `1.:cn` / `- [ ]:star`），渲染与编辑态识别同一份 ID。

use super::*;

const POPUP_WIDTH: f32 = 528.0;
const CARD_W: f32 = 88.0;
const CARD_H: f32 = 68.0;
const GRID_GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListKind {
    Unordered,
    Ordered,
    Task,
}

impl ListKind {
    fn label(self) -> &'static str {
        match self {
            ListKind::Unordered => "无序列表",
            ListKind::Ordered => "有序列表",
            ListKind::Task => "任务列表",
        }
    }
}

/// 用户点选的具体列表样式：`prefix` 直接交给 `editor::apply_prefix`，
/// 空字符串表示「无列表」——把当前段落/所选段落的列表标记剥掉。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ListPick {
    pub prefix: String,
    pub label: &'static str,
}

impl ListPick {
    fn clear() -> Self {
        Self {
            prefix: String::new(),
            label: "无",
        }
    }

    fn unordered(style: &'static str, label: &'static str) -> Self {
        let prefix = if style.is_empty() {
            String::new()
        } else if style == "disc" {
            "- ".to_string()
        } else {
            format!("-:{style} ")
        };
        Self { prefix, label }
    }

    fn ordered(style: &'static str, label: &'static str) -> Self {
        let prefix = match style {
            "default" | "" => "1. ".to_string(),
            "ar-rparen" => "1) ".to_string(),
            other => format!("1.:{other} "),
        };
        Self { prefix, label }
    }

    fn task(style: &'static str, label: &'static str) -> Self {
        let prefix = if style.is_empty() || style == "checkbox" {
            "- [ ] ".to_string()
        } else {
            format!("- [ ]:{style} ")
        };
        Self { prefix, label }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BulletGlyph {
    None,
    Disc,
    Circle,
    Square,
    SquareOutline,
    Diamond,
    DiamondOutline,
    DiamondDots,
    Arrow,
    Triangle,
    TriangleOutline,
    Chevron,
    Check,
    Star,
    StarOutline,
    Heart,
    HeartOutline,
    Hash,
    Crown,
    Pin,
    Flower,
    Asterisk,
    Dots,
    Checkbox,
}

struct BulletPreset {
    glyph: BulletGlyph,
    tip: &'static str,
    default: bool,
    /// 写入列表标记的样式 ID；空字符串表示「无列表」（清除格式）。
    style: &'static str,
}

const UNORDERED_PRESETS: &[BulletPreset] = &[
    BulletPreset {
        glyph: BulletGlyph::None,
        tip: "无",
        default: false,
        style: "",
    },
    BulletPreset {
        glyph: BulletGlyph::Disc,
        tip: "实心圆（默认）",
        default: true,
        style: "disc",
    },
    BulletPreset {
        glyph: BulletGlyph::Square,
        tip: "实心方块",
        default: false,
        style: "square",
    },
    BulletPreset {
        glyph: BulletGlyph::Diamond,
        tip: "实心菱形",
        default: false,
        style: "diamond",
    },
    BulletPreset {
        glyph: BulletGlyph::DiamondDots,
        tip: "四点菱形",
        default: false,
        style: "diamond-dots",
    },
    BulletPreset {
        glyph: BulletGlyph::Arrow,
        tip: "实心箭头",
        default: false,
        style: "arrow",
    },
    BulletPreset {
        glyph: BulletGlyph::Check,
        tip: "对勾",
        default: false,
        style: "check",
    },
    BulletPreset {
        glyph: BulletGlyph::StarOutline,
        tip: "空心星形",
        default: false,
        style: "star-outline",
    },
];

const UNORDERED_OTHER: &[BulletPreset] = &[
    BulletPreset {
        glyph: BulletGlyph::Triangle,
        tip: "实心三角",
        default: false,
        style: "triangle",
    },
    BulletPreset {
        glyph: BulletGlyph::Star,
        tip: "实心星形",
        default: false,
        style: "star",
    },
    BulletPreset {
        glyph: BulletGlyph::Arrow,
        tip: "小箭头",
        default: false,
        style: "arrow-small",
    },
    BulletPreset {
        glyph: BulletGlyph::Diamond,
        tip: "实心菱形",
        default: false,
        style: "diamond2",
    },
    BulletPreset {
        glyph: BulletGlyph::Chevron,
        tip: "尖括号",
        default: false,
        style: "chevron",
    },
    BulletPreset {
        glyph: BulletGlyph::DiamondOutline,
        tip: "空心菱形",
        default: false,
        style: "diamond-outline",
    },
    BulletPreset {
        glyph: BulletGlyph::Circle,
        tip: "空心圆",
        default: false,
        style: "circle",
    },
    BulletPreset {
        glyph: BulletGlyph::SquareOutline,
        tip: "空心方块",
        default: false,
        style: "square-outline",
    },
    BulletPreset {
        glyph: BulletGlyph::HeartOutline,
        tip: "空心爱心",
        default: false,
        style: "heart-outline",
    },
    BulletPreset {
        glyph: BulletGlyph::Hash,
        tip: "井号",
        default: false,
        style: "hash",
    },
    BulletPreset {
        glyph: BulletGlyph::Crown,
        tip: "皇冠",
        default: false,
        style: "crown",
    },
    BulletPreset {
        glyph: BulletGlyph::Heart,
        tip: "实心爱心",
        default: false,
        style: "heart",
    },
    BulletPreset {
        glyph: BulletGlyph::Pin,
        tip: "定位",
        default: false,
        style: "pin",
    },
    BulletPreset {
        glyph: BulletGlyph::Flower,
        tip: "花朵",
        default: false,
        style: "flower",
    },
    BulletPreset {
        glyph: BulletGlyph::Asterisk,
        tip: "星号",
        default: false,
        style: "asterisk",
    },
    BulletPreset {
        glyph: BulletGlyph::Disc,
        tip: "大圆点",
        default: false,
        style: "disc-large",
    },
    BulletPreset {
        glyph: BulletGlyph::Dots,
        tip: "圆点组合",
        default: false,
        style: "dots",
    },
    BulletPreset {
        glyph: BulletGlyph::TriangleOutline,
        tip: "空心三角",
        default: false,
        style: "triangle-outline",
    },
    BulletPreset {
        glyph: BulletGlyph::Chevron,
        tip: "右尖括号",
        default: false,
        style: "chevron-right",
    },
    BulletPreset {
        glyph: BulletGlyph::Check,
        tip: "勾选标记",
        default: false,
        style: "check-mark",
    },
];

struct OrderedPreset {
    rows: [&'static str; 3],
    tip: &'static str,
    default: bool,
    none: bool,
    /// 写入列表标记的样式 ID；空字符串表示「无列表」或传统默认格式。
    style: &'static str,
}

const ORDERED_PRESETS: &[OrderedPreset] = &[
    OrderedPreset {
        rows: ["", "", ""],
        tip: "无",
        default: false,
        none: true,
        style: "",
    },
    OrderedPreset {
        rows: ["一.", "二.", "三."],
        tip: "中文数字",
        default: false,
        none: false,
        style: "cn",
    },
    OrderedPreset {
        rows: ["(一)", "(二)", "(三)"],
        tip: "中文数字括号",
        default: false,
        none: false,
        style: "cn-paren",
    },
    OrderedPreset {
        rows: ["1.", "2.", "3."],
        tip: "阿拉伯数字（默认）",
        default: true,
        none: false,
        style: "default",
    },
    OrderedPreset {
        rows: ["(1)", "(2)", "(3)"],
        tip: "阿拉伯数字括号",
        default: false,
        none: false,
        style: "ar-paren",
    },
    OrderedPreset {
        rows: ["①", "②", "③"],
        tip: "带圈数字",
        default: false,
        none: false,
        style: "circled",
    },
    OrderedPreset {
        rows: ["1)", "2)", "3)"],
        tip: "右括号数字",
        default: false,
        none: false,
        style: "ar-rparen",
    },
    OrderedPreset {
        rows: ["A.", "B.", "C."],
        tip: "大写字母",
        default: false,
        none: false,
        style: "alpha-upper",
    },
    OrderedPreset {
        rows: ["a.", "b.", "c."],
        tip: "小写字母",
        default: false,
        none: false,
        style: "alpha-lower",
    },
];

const ORDERED_MULTI: &[OrderedPreset] = &[
    OrderedPreset {
        rows: ["一.", "(一)", "1."],
        tip: "中文数字多级",
        default: false,
        none: false,
        style: "multi-cn",
    },
    OrderedPreset {
        rows: ["一.", "1.", "(1)"],
        tip: "中文数字混合多级",
        default: false,
        none: false,
        style: "multi-cn-mix",
    },
    OrderedPreset {
        rows: ["(一)", "1.", "(1)"],
        tip: "括号数字多级",
        default: false,
        none: false,
        style: "multi-paren",
    },
    OrderedPreset {
        rows: ["第一章", "一、", "1."],
        tip: "章节编号",
        default: false,
        none: false,
        style: "chapter",
    },
    OrderedPreset {
        rows: ["1.", "1.1.", "1.1.1."],
        tip: "小数点分级",
        default: false,
        none: false,
        style: "decimal",
    },
    OrderedPreset {
        rows: ["1.", "1.1", "1.1.1"],
        tip: "小数点无尾点",
        default: false,
        none: false,
        style: "decimal-noend",
    },
    OrderedPreset {
        rows: ["第一章", "第一节", "第一条"],
        tip: "中文条款",
        default: false,
        none: false,
        style: "clauses",
    },
    OrderedPreset {
        rows: ["一.", "1.", "1.1."],
        tip: "混合多级",
        default: false,
        none: false,
        style: "mix",
    },
    OrderedPreset {
        rows: ["1.1", "1.1.1", "1.1.1.1"],
        tip: "多级小数",
        default: false,
        none: false,
        style: "multi-decimal",
    },
    OrderedPreset {
        rows: ["一、", "1.", "(1)"],
        tip: "中文顿号多级",
        default: false,
        none: false,
        style: "cn-dun-multi",
    },
];

struct TaskPreset {
    glyph: BulletGlyph,
    tip: &'static str,
    default: bool,
    /// 写入 `- [ ]:<style>` 的样式 ID；`checkbox` 使用传统 `- [ ] `。
    style: &'static str,
}

const TASK_PRESETS: &[TaskPreset] = &[
    TaskPreset {
        glyph: BulletGlyph::Checkbox,
        tip: "复选框（默认）",
        default: true,
        style: "checkbox",
    },
    TaskPreset {
        glyph: BulletGlyph::SquareOutline,
        tip: "空心方块",
        default: false,
        style: "square-outline",
    },
    TaskPreset {
        glyph: BulletGlyph::Circle,
        tip: "空心圆圈",
        default: false,
        style: "circle",
    },
    TaskPreset {
        glyph: BulletGlyph::DiamondOutline,
        tip: "空心菱形",
        default: false,
        style: "diamond-outline",
    },
    TaskPreset {
        glyph: BulletGlyph::Square,
        tip: "实心方块",
        default: false,
        style: "square",
    },
    TaskPreset {
        glyph: BulletGlyph::Disc,
        tip: "实心圆点",
        default: false,
        style: "disc",
    },
    TaskPreset {
        glyph: BulletGlyph::Check,
        tip: "对勾",
        default: false,
        style: "check",
    },
    TaskPreset {
        glyph: BulletGlyph::Star,
        tip: "星形",
        default: false,
        style: "star",
    },
    TaskPreset {
        glyph: BulletGlyph::Heart,
        tip: "爱心",
        default: false,
        style: "heart",
    },
    TaskPreset {
        glyph: BulletGlyph::Pin,
        tip: "定位",
        default: false,
        style: "pin",
    },
];

fn diamond_points(c: egui::Pos2, r: f32) -> Vec<egui::Pos2> {
    vec![
        egui::pos2(c.x, c.y - r),
        egui::pos2(c.x + r, c.y),
        egui::pos2(c.x, c.y + r),
        egui::pos2(c.x - r, c.y),
    ]
}

fn star_points(c: egui::Pos2, outer: f32, inner: f32) -> Vec<egui::Pos2> {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let r = if i % 2 == 0 { outer } else { inner };
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        pts.push(egui::pos2(c.x + a.cos() * r, c.y + a.sin() * r));
    }
    pts
}

fn paint_glyph(painter: &egui::Painter, c: egui::Pos2, color: egui::Color32, glyph: BulletGlyph) {
    let stroke = egui::Stroke::new(1.4, color);
    let v = |x: f32, y: f32| egui::pos2(c.x + x, c.y + y);
    match glyph {
        BulletGlyph::None => {
            painter.circle_stroke(c, 6.8, egui::Stroke::new(1.3, color));
            painter.line_segment([v(-4.8, 4.8), v(4.8, -4.8)], stroke);
        }
        BulletGlyph::Disc => {
            painter.circle_filled(c, 3.0, color);
        }
        BulletGlyph::Circle | BulletGlyph::Checkbox => {
            painter.circle_stroke(c, 3.1, stroke);
        }
        BulletGlyph::Square => {
            painter.rect_filled(
                egui::Rect::from_center_size(c, egui::vec2(5.4, 5.4)),
                0.5,
                color,
            );
        }
        BulletGlyph::SquareOutline => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(5.8, 5.8)),
                0.5,
                stroke,
                egui::StrokeKind::Outside,
            );
        }
        BulletGlyph::Diamond => {
            painter.add(egui::Shape::convex_polygon(
                diamond_points(c, 4.2),
                color,
                egui::Stroke::NONE,
            ));
        }
        BulletGlyph::DiamondOutline => {
            painter.add(egui::Shape::line(diamond_points(c, 4.2), stroke));
            painter.line_segment([v(-4.2, 0.0), v(0.0, -4.2)], stroke);
        }
        BulletGlyph::DiamondDots => {
            for (dx, dy) in [(-2.6, -2.6), (2.6, -2.6), (-2.6, 2.6), (2.6, 2.6)] {
                painter.add(egui::Shape::convex_polygon(
                    diamond_points(v(dx, dy), 1.5),
                    color,
                    egui::Stroke::NONE,
                ));
            }
        }
        BulletGlyph::Arrow | BulletGlyph::Triangle => {
            painter.add(egui::Shape::convex_polygon(
                vec![v(4.5, 0.0), v(-3.0, -3.8), v(-3.0, 3.8)],
                color,
                egui::Stroke::NONE,
            ));
        }
        BulletGlyph::TriangleOutline => {
            painter.add(egui::Shape::line(
                vec![v(4.2, 0.0), v(-2.8, -3.6), v(-2.8, 3.6), v(4.2, 0.0)],
                stroke,
            ));
        }
        BulletGlyph::Chevron => {
            painter.line_segment([v(-2.8, -4.2), v(2.2, 0.0)], stroke);
            painter.line_segment([v(2.2, 0.0), v(-2.8, 4.2)], stroke);
        }
        BulletGlyph::Check => {
            painter.line_segment([v(-4.4, 0.0), v(-1.2, 3.4)], stroke);
            painter.line_segment([v(-1.2, 3.4), v(4.8, -4.0)], stroke);
        }
        BulletGlyph::Star => {
            painter.add(egui::Shape::convex_polygon(
                star_points(c, 5.4, 2.4),
                color,
                egui::Stroke::NONE,
            ));
        }
        BulletGlyph::StarOutline => {
            let mut pts = star_points(c, 5.2, 2.3);
            pts.push(pts[0]);
            painter.add(egui::Shape::line(pts, stroke));
        }
        BulletGlyph::Heart | BulletGlyph::HeartOutline => {
            let filled = glyph == BulletGlyph::Heart;
            let a = v(-2.2, -1.7);
            let b = v(2.2, -1.7);
            if filled {
                painter.circle_filled(a, 2.4, color);
                painter.circle_filled(b, 2.4, color);
                painter.add(egui::Shape::convex_polygon(
                    vec![v(-4.3, -0.3), v(4.3, -0.3), v(0.0, 5.2)],
                    color,
                    egui::Stroke::NONE,
                ));
            } else {
                painter.circle_stroke(a, 2.35, stroke);
                painter.circle_stroke(b, 2.35, stroke);
                painter.line_segment([v(-4.25, 0.0), v(0.0, 5.2)], stroke);
                painter.line_segment([v(4.25, 0.0), v(0.0, 5.2)], stroke);
            }
        }
        BulletGlyph::Hash => {
            painter.line_segment([v(-2.3, -4.6), v(-1.3, 4.6)], stroke);
            painter.line_segment([v(1.8, -4.6), v(2.8, 4.6)], stroke);
            painter.line_segment([v(-4.5, -1.8), v(4.5, -1.8)], stroke);
            painter.line_segment([v(-4.5, 1.8), v(4.5, 1.8)], stroke);
        }
        BulletGlyph::Crown => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    v(-5.0, 3.2),
                    v(-5.5, -3.2),
                    v(-2.2, 0.0),
                    v(0.0, -4.4),
                    v(2.2, 0.0),
                    v(5.5, -3.2),
                    v(5.0, 3.2),
                ],
                color,
                egui::Stroke::NONE,
            ));
        }
        BulletGlyph::Pin => {
            painter.circle_filled(v(0.0, -1.6), 2.9, color);
            painter.add(egui::Shape::convex_polygon(
                vec![v(-2.6, 0.1), v(2.6, 0.1), v(0.0, 5.2)],
                color,
                egui::Stroke::NONE,
            ));
            painter.circle_filled(v(0.0, -1.6), 1.1, egui::Color32::WHITE);
        }
        BulletGlyph::Flower => {
            for (dx, dy) in [(0.0, -3.2), (3.2, 0.0), (0.0, 3.2), (-3.2, 0.0)] {
                painter.circle_filled(v(dx, dy), 1.6, color);
            }
            painter.circle_filled(c, 1.4, color);
        }
        BulletGlyph::Asterisk => {
            for i in 0..3 {
                let a = i as f32 * std::f32::consts::PI / 3.0;
                let dx = a.cos() * 4.8;
                let dy = a.sin() * 4.8;
                painter.line_segment([v(-dx, -dy), v(dx, dy)], stroke);
            }
        }
        BulletGlyph::Dots => {
            for (dx, dy) in [
                (-3.2, -3.2),
                (3.2, -3.2),
                (-3.2, 3.2),
                (3.2, 3.2),
                (0.0, 0.0),
            ] {
                painter.circle_filled(v(dx, dy), 1.35, color);
            }
        }
    }
}

fn draw_preview_line(painter: &egui::Painter, theme: &Theme, y: f32, x0: f32, x1: f32) {
    painter.line_segment(
        [egui::pos2(x0, y), egui::pos2(x1, y)],
        egui::Stroke::new(1.35, theme.dim.gamma_multiply(0.45)),
    );
}

fn draw_bullet_preview(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    glyph: BulletGlyph,
) {
    let color = theme.dim.lerp_to_gamma(theme.text, 0.58);
    if glyph == BulletGlyph::None {
        paint_glyph(painter, rect.center() - egui::vec2(0.0, 1.0), color, glyph);
        return;
    }
    for i in 0..3 {
        let y = rect.top() + 14.0 + i as f32 * 15.0;
        paint_glyph(painter, egui::pos2(rect.left() + 17.0, y), color, glyph);
        draw_preview_line(painter, theme, y, rect.left() + 29.0, rect.right() - 10.0);
    }
}

fn draw_ordered_preview(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    preset: &OrderedPreset,
) {
    if preset.none {
        paint_glyph(
            painter,
            rect.center() - egui::vec2(0.0, 1.0),
            theme.dim.lerp_to_gamma(theme.text, 0.58),
            BulletGlyph::None,
        );
        return;
    }
    let color = theme.dim.lerp_to_gamma(theme.text, 0.45);
    for i in 0..3 {
        let y = rect.top() + 14.0 + i as f32 * 15.0;
        let font = if preset.rows[i].len() > 3 {
            egui::FontId::proportional(9.0)
        } else {
            egui::FontId::proportional(10.5)
        };
        painter.text(
            egui::pos2(rect.left() + 8.0, y),
            egui::Align2::LEFT_CENTER,
            preset.rows[i],
            font,
            color,
        );
        draw_preview_line(painter, theme, y, rect.left() + 42.0, rect.right() - 8.0);
    }
}

fn draw_task_marker(
    painter: &egui::Painter,
    c: egui::Pos2,
    color: egui::Color32,
    glyph: BulletGlyph,
    checked: bool,
) {
    let stroke = egui::Stroke::new(1.4, color);
    if glyph == BulletGlyph::Checkbox {
        let box_rect = egui::Rect::from_center_size(c, egui::vec2(7.0, 7.0));
        if checked {
            painter.rect_filled(box_rect, 1.2, color);
            let white = egui::Stroke::new(1.3, egui::Color32::WHITE);
            painter.line_segment(
                [c + egui::vec2(-2.3, 0.0), c + egui::vec2(-0.5, 1.8)],
                white,
            );
            painter.line_segment(
                [c + egui::vec2(-0.5, 1.8), c + egui::vec2(2.6, -2.0)],
                white,
            );
        } else {
            painter.rect_stroke(box_rect, 1.2, stroke, egui::StrokeKind::Outside);
        }
        return;
    }
    paint_glyph(painter, c, color, glyph);
    if checked {
        let check = egui::Stroke::new(1.2, theme_check_color(color));
        painter.line_segment(
            [c + egui::vec2(-2.6, 0.0), c + egui::vec2(-0.6, 2.0)],
            check,
        );
        painter.line_segment(
            [c + egui::vec2(-0.6, 2.0), c + egui::vec2(2.8, -2.2)],
            check,
        );
    }
}

/// 给勾选叠加层选一个与标记区分得开的颜色：标记是深色时用白，浅色时用深灰。
fn theme_check_color(marker: egui::Color32) -> egui::Color32 {
    let l = marker.r() as u32 + marker.g() as u32 + marker.b() as u32;
    if l > 390 {
        egui::Color32::from_rgb(60, 60, 60)
    } else {
        egui::Color32::WHITE
    }
}

fn draw_task_preview(painter: &egui::Painter, rect: egui::Rect, theme: &Theme, glyph: BulletGlyph) {
    let color = theme.dim.lerp_to_gamma(theme.text, 0.55);
    for i in 0..3 {
        let y = rect.top() + 14.0 + i as f32 * 15.0;
        let c = egui::pos2(rect.left() + 16.0, y);
        let checked = i == 0 && glyph != BulletGlyph::SquareOutline && glyph != BulletGlyph::Circle;
        draw_task_marker(painter, c, color, glyph, checked);
        draw_preview_line(painter, theme, y, rect.left() + 29.0, rect.right() - 10.0);
    }
}

fn preset_card(
    ui: &mut egui::Ui,
    theme: &Theme,
    default: bool,
    tip: &str,
    draw: impl FnOnce(&egui::Painter, egui::Rect, &Theme),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(CARD_W, CARD_H), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if default {
            theme.accent.gamma_multiply(0.06)
        } else if resp.hovered() {
            theme.code_bg
        } else {
            theme.bg
        };
        let border = if default {
            theme.accent
        } else if resp.hovered() {
            theme.accent.gamma_multiply(0.55)
        } else {
            theme.border
        };
        painter.rect_filled(rect, egui::CornerRadius::same(5), bg);
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(5),
            egui::Stroke::new(if default { 1.4 } else { 1.0 }, border),
            egui::StrokeKind::Inside,
        );
        draw(painter, rect, theme);
        if default {
            painter.text(
                egui::pos2(rect.center().x, rect.bottom() - 8.0),
                egui::Align2::CENTER_CENTER,
                "默认",
                egui::FontId::proportional(9.5),
                theme.accent,
            );
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn kind_tab(ui: &mut egui::Ui, theme: &Theme, kind: ListKind, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(118.0, 30.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            theme.accent.gamma_multiply(0.14)
        } else if resp.hovered() {
            theme.dim.gamma_multiply(0.10)
        } else {
            egui::Color32::TRANSPARENT
        };
        if bg != egui::Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(6), bg);
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            kind.label(),
            egui::FontId::proportional(13.0),
            if selected { theme.accent } else { theme.text },
        );
        if selected {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 22.0, rect.bottom() - 2.0),
                    egui::vec2(rect.width() - 44.0, 2.0),
                ),
                egui::CornerRadius::same(1),
                theme.accent,
            );
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section_title(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(text).size(12.0).color(theme.dim));
    ui.add_space(1.0);
}

fn preview_grid(ui: &mut egui::Ui, mut add_cards: impl FnMut(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(GRID_GAP, GRID_GAP);
        add_cards(ui);
    });
}

/// 在工具条「列表」按钮下方打开样式选择弹窗；点选样式返回对应的列表标记前缀。
pub(super) fn list_picker_popup(button: &egui::Response, theme: &Theme) -> Option<ListPick> {
    let mut picked: Option<ListPick> = None;
    egui::Popup::menu(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(POPUP_WIDTH)
        .show(|ui| {
            ui.set_min_width(POPUP_WIDTH - 16.0);
            ui.set_max_width(POPUP_WIDTH - 16.0);
            let tab_id = egui::Id::unique("toolbar_list_picker_tab");
            let mut tab = ui
                .ctx()
                .memory(|m| m.data.get_temp::<ListKind>(tab_id))
                .unwrap_or(ListKind::Unordered);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for kind in [ListKind::Unordered, ListKind::Ordered, ListKind::Task] {
                    let resp = kind_tab(ui, theme, kind, tab == kind);
                    if resp.clicked() {
                        tab = kind;
                        ui.ctx().memory_mut(|m| m.data.insert_temp(tab_id, tab));
                    }
                }
            });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt("toolbar_list_picker_scroll")
                .max_height(430.0)
                .auto_shrink([false, true])
                .show(ui, |ui| match tab {
                    ListKind::Unordered => {
                        section_title(ui, theme, "预设样式");
                        preview_grid(ui, |ui| {
                            for preset in UNORDERED_PRESETS {
                                let resp = preset_card(
                                    ui,
                                    theme,
                                    preset.default,
                                    preset.tip,
                                    |p, rect, theme| {
                                        draw_bullet_preview(p, rect, theme, preset.glyph);
                                    },
                                );
                                if resp.clicked() {
                                    picked = Some(ListPick::unordered(preset.style, preset.tip));
                                    ui.close();
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        section_title(ui, theme, "其他样式");
                        preview_grid(ui, |ui| {
                            for preset in UNORDERED_OTHER {
                                let resp = preset_card(
                                    ui,
                                    theme,
                                    preset.default,
                                    preset.tip,
                                    |p, rect, theme| {
                                        draw_bullet_preview(p, rect, theme, preset.glyph);
                                    },
                                );
                                if resp.clicked() {
                                    picked = Some(ListPick::unordered(preset.style, preset.tip));
                                    ui.close();
                                }
                            }
                        });
                    }
                    ListKind::Ordered => {
                        section_title(ui, theme, "编号");
                        preview_grid(ui, |ui| {
                            for preset in ORDERED_PRESETS {
                                let resp = preset_card(
                                    ui,
                                    theme,
                                    preset.default,
                                    preset.tip,
                                    |p, rect, theme| {
                                        draw_ordered_preview(p, rect, theme, preset);
                                    },
                                );
                                if resp.clicked() {
                                    picked = Some(if preset.none {
                                        ListPick::clear()
                                    } else {
                                        ListPick::ordered(preset.style, preset.tip)
                                    });
                                    ui.close();
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        section_title(ui, theme, "多级编号");
                        preview_grid(ui, |ui| {
                            for preset in ORDERED_MULTI {
                                let resp = preset_card(
                                    ui,
                                    theme,
                                    preset.default,
                                    preset.tip,
                                    |p, rect, theme| {
                                        draw_ordered_preview(p, rect, theme, preset);
                                    },
                                );
                                if resp.clicked() {
                                    picked = Some(if preset.none {
                                        ListPick::clear()
                                    } else {
                                        ListPick::ordered(preset.style, preset.tip)
                                    });
                                    ui.close();
                                }
                            }
                        });
                    }
                    ListKind::Task => {
                        section_title(ui, theme, "任务列表样式");
                        preview_grid(ui, |ui| {
                            for preset in TASK_PRESETS {
                                let resp = preset_card(
                                    ui,
                                    theme,
                                    preset.default,
                                    preset.tip,
                                    |p, rect, theme| {
                                        draw_task_preview(p, rect, theme, preset.glyph);
                                    },
                                );
                                if resp.clicked() {
                                    picked = Some(ListPick::task(preset.style, preset.tip));
                                    ui.close();
                                }
                            }
                        });
                    }
                });
        });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 弹窗里的每一张样式卡片都要映射到各自不同的标记前缀（「无」除外），
    /// 不能像以前那样无序全写 `- `、有序全写 `1. `、任务全写 `- [ ] `。
    #[test]
    fn every_list_preset_has_its_own_prefix() {
        let mut unordered = Vec::new();
        for preset in UNORDERED_PRESETS.iter().skip(1).chain(UNORDERED_OTHER) {
            assert!(!preset.style.is_empty(), "{}", preset.tip);
            let pick = ListPick::unordered(preset.style, preset.tip);
            assert!(!pick.prefix.is_empty(), "{}", preset.tip);
            assert!(
                !unordered.contains(&pick.prefix),
                "无序样式前缀重复：{pick:?}"
            );
            unordered.push(pick.prefix);
        }
        assert_eq!(
            unordered.len(),
            27,
            "1 个默认 + 7 预设 + 20 其他 = 28 张卡片"
        );
        assert_eq!(ListPick::unordered("disc", "默认").prefix, "- ");
        assert_eq!(ListPick::unordered("square", "").prefix, "-:square ");
        assert_eq!(
            ListPick::unordered("", "无").prefix,
            "",
            "「无」应清除列表格式"
        );

        let mut ordered = Vec::new();
        for preset in ORDERED_PRESETS
            .iter()
            .filter(|p| !p.none)
            .chain(ORDERED_MULTI)
        {
            let pick = ListPick::ordered(preset.style, preset.tip);
            assert!(!pick.prefix.is_empty(), "{}", preset.tip);
            assert!(
                !ordered.contains(&pick.prefix),
                "有序样式前缀重复：{pick:?} ({})",
                preset.tip
            );
            ordered.push(pick.prefix);
        }
        assert_eq!(ordered.len(), 18, "8 个编号 + 10 个多级编号");
        assert_eq!(ListPick::ordered("default", "").prefix, "1. ");
        assert_eq!(ListPick::ordered("ar-rparen", "").prefix, "1) ");
        assert_eq!(ListPick::ordered("cn", "").prefix, "1.:cn ");
        assert_eq!(
            ListPick::ordered("multi-decimal", "").prefix,
            "1.:multi-decimal "
        );
        assert!(
            ORDERED_PRESETS
                .iter()
                .any(|p| p.none && ListPick::clear().prefix.is_empty()),
            "有序列表也有「无」卡片"
        );

        let mut task = Vec::new();
        for preset in TASK_PRESETS {
            let pick = ListPick::task(preset.style, preset.tip);
            assert!(!pick.prefix.is_empty(), "{}", preset.tip);
            assert!(
                !task.contains(&pick.prefix),
                "任务样式前缀重复：{pick:?} ({})",
                preset.tip
            );
            task.push(pick.prefix);
        }
        assert_eq!(task.len(), 10, "10 张任务样式卡片");
        assert_eq!(ListPick::task("checkbox", "").prefix, "- [ ] ");
        assert_eq!(ListPick::task("star", "").prefix, "- [ ]:star ");
        assert_eq!(ListPick::task("circle", "").prefix, "- [ ]:circle ");
    }
}
