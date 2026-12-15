//! 架构图编辑器：顶部选项卡 + 中间自绘画布 + 右侧快捷抽屉。
//! 画布与数据模型在 `markd-ui-architecture`，这里只负责独立窗口外壳和应用层布局。

use super::*;

/// 右侧抽屉宽度，与思维导图的样式面板同一量级。
const ARCH_DRAWER_W: f32 = 220.0;
/// 画布左侧图形库宽度；折叠后只留一条竖向入口。
const ARCH_LIB_W: f32 = 236.0;
/// 两侧抽屉折叠后的边缘把手宽度。
const ARCH_EDGE_W: f32 = 24.0;
/// 底部状态栏高度；工作区高度要扣掉它，否则会被画布吃光。
const ARCH_STATUS_H: f32 = 28.0;
/// Ribbon 盒子宽高：上区 0.8cm≈30px；下区实测 76px≈3cm，2cm 按比例改为 50px。
const RIBBON_BOX_W: f32 = 50.0;
const RIBBON_GAP: f32 = 2.0;
const RIBBON_ICON_H: f32 = 30.0;
const RIBBON_TEXT_H: f32 = 50.0;
const RIBBON_BOX_H: f32 = RIBBON_ICON_H + RIBBON_TEXT_H;
/// 字体与段落组合面板：约 10cm×2cm。
const TYPO_BOX_W: f32 = 420.0;
const TYPO_BOX_H: f32 = 82.0;
/// 撤销/重做/复制/粘贴/格式刷/剪切/删除快捷盒子：两排（4 + 3）。
const QUICK_BOX_W: f32 = 136.0;
const QUICK_BOX_ITEM: f32 = 24.0;
const QUICK_BOX_GAP: f32 = 6.0;
/// 字体段落面板里小按钮的底色与悬浮/激活色。
const TYPO_TILE_BG: egui::Color32 = egui::Color32::TRANSPARENT;
const TYPO_TILE_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0xEE, 0xF0, 0xF7);
const TYPO_FAMILY_BG: egui::Color32 = egui::Color32::from_rgb(0xFC, 0xFC, 0xFC);
const TYPO_ALIGN_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0xE9, 0xE9, 0xE9);
const TYPO_FAMILY_W: f32 = 170.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeIcon {
    Text,
    Note,
    Rounded,
    Ellipse,
    Rect,
    Square,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Cloud,
    Cylinder,
    Database,
    Plus,
    Braces,
    Code,
    Pyramid1,
    Pyramid2,
    Pyramid3,
    Pyramid4,
    Pyramid5,
    Pyramid6,
    Pyramid7,
    Pyramid8,
    Pyramid9,
    BpmnDocument,
    BpmnBracket,
    BpmnDashed,
    BpmnCylinder,
    BpmnHexagon,
    BpmnEnvelope,
    BpmnDocumentMark,
    BpmnDocumentGear,
    BpmnHexagonLock,
    UmlClass,
    UmlInterface,
    UmlEnum,
    UmlPackage,
    SeqActor,
    SeqLifeline,
    SeqParticipant,
    SeqMessage,
    Lane,
    Pool,
    Phase,
    Gate,
}

#[derive(Clone, Copy)]
pub(crate) struct ShapePreset {
    pub(crate) label: &'static str,
    pub(crate) text: &'static str,
    pub(crate) icon: ShapeIcon,
    pub(crate) shape: markd_ui_architecture::NodeShape,
    pub(crate) size: egui::Vec2,
    pub(crate) fill: egui::Color32,
    pub(crate) stroke: egui::Color32,
    pub(crate) radius: f32,
}

struct ShapeCategory {
    name: &'static str,
    items: Vec<ShapePreset>,
}

fn mix_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    egui::Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

fn preset(
    style: &markd_ui_architecture::ArchitectureStyle,
    label: &'static str,
    text: &'static str,
    icon: ShapeIcon,
    shape: markd_ui_architecture::NodeShape,
    accent: egui::Color32,
    size: egui::Vec2,
) -> ShapePreset {
    let base_fill = style.fill(shape);
    let base_stroke = style.stroke(shape);
    ShapePreset {
        label,
        text,
        icon,
        shape,
        size,
        fill: mix_color(base_fill, accent, 0.42),
        stroke: mix_color(base_stroke, accent, 0.72),
        radius: if shape == markd_ui_architecture::NodeShape::Rect {
            2.0
        } else {
            style.corner_radius
        },
    }
}

fn preset_style(item: ShapePreset) -> markd_ui_architecture::NodeStyleOverride {
    markd_ui_architecture::NodeStyleOverride {
        fill: Some(item.fill),
        stroke: Some(item.stroke),
        corner_radius: Some(item.radius),
        ..Default::default()
    }
}

/// 底部状态栏的视图导航按钮：外框 + 内框，和参考图的嵌套方框一致。
fn view_nav_button(ui: &mut egui::Ui, open: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    let color = if response.hovered() || open {
        ui.visuals().widgets.active.fg_stroke.color
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };
    let stroke = egui::Stroke::new(1.4, color);
    let painter = ui.painter();
    painter.rect_stroke(rect.shrink(1.0), 2.0, stroke, egui::StrokeKind::Inside);
    painter.rect_stroke(rect.shrink(6.0), 1.0, stroke, egui::StrokeKind::Inside);
    response
        .on_hover_text(if open {
            "关闭视图导航"
        } else {
            "打开视图导航"
        })
        .clicked()
}

#[allow(dead_code)]
fn paint_dropdown_caret(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let s = 4.0;
    let stroke = egui::Stroke::new(1.2, color);
    painter.line_segment(
        [egui::pos2(center.x - s, center.y - s * 0.35), center],
        stroke,
    );
    painter.line_segment(
        [center, egui::pos2(center.x + s, center.y - s * 0.35)],
        stroke,
    );
}

/// 按 Tabler Icons 的 24x24 线性图标语义，用 egui 线段重画 Ribbon 操作图标。
fn draw_ribbon_icon(painter: &egui::Painter, rect: egui::Rect, glyph: &str, color: egui::Color32) {
    let s = rect.width() / 24.0;
    let p = |x: f32, y: f32| egui::pos2(rect.left() + x * s, rect.top() + y * s);
    let stroke = egui::Stroke::new(1.8 * s / 1.6, color);
    let stroke_thin = egui::Stroke::new(1.4 * s / 1.6, color);
    let line = |x1: f32, y1: f32, x2: f32, y2: f32, st: egui::Stroke| {
        painter.line_segment([p(x1, y1), p(x2, y2)], st);
    };
    let path = |pts: &[(f32, f32)], st: egui::Stroke| {
        for pair in pts.windows(2) {
            painter.line_segment([p(pair[0].0, pair[0].1), p(pair[1].0, pair[1].1)], st);
        }
    };
    let rect_stroke = |x1: f32, y1: f32, x2: f32, y2: f32, st: egui::Stroke| {
        painter.rect_stroke(
            egui::Rect::from_two_pos(p(x1, y1), p(x2, y2)),
            2.0 * s,
            st,
            egui::StrokeKind::Inside,
        );
    };
    let circle = |x: f32, y: f32, r: f32, st: egui::Stroke| {
        painter.circle_stroke(p(x, y), r * s, st);
    };

    match glyph {
        "↶" => {
            // RemixIcon arrow-go-back-line：左向箭头 + 回环折线。
            path(&[(8.4, 2.5), (2.0, 6.0), (8.4, 9.5)], stroke);
            path(&[(4.0, 7.0), (13.0, 7.0)], stroke);
            path(
                &[
                    (13.0, 7.0),
                    (16.3, 7.0),
                    (19.0, 9.7),
                    (19.0, 13.0),
                    (16.3, 16.0),
                    (13.0, 19.0),
                    (4.0, 19.0),
                ],
                stroke,
            );
        }
        "↷" => {
            // RemixIcon arrow-go-forward-line：右向箭头 + 反向回环折线。
            path(&[(15.6, 2.5), (22.0, 6.0), (15.6, 9.5)], stroke);
            path(&[(20.0, 7.0), (11.0, 7.0)], stroke);
            path(
                &[
                    (11.0, 7.0),
                    (7.7, 7.0),
                    (5.0, 9.7),
                    (5.0, 13.0),
                    (7.7, 16.0),
                    (11.0, 19.0),
                    (20.0, 19.0),
                ],
                stroke,
            );
        }
        "⧉" => {
            // Tabler copy。
            rect_stroke(7.0, 9.7, 20.7, 20.0, stroke);
            path(
                &[
                    (4.0, 16.7),
                    (3.0, 15.7),
                    (3.0, 6.0),
                    (4.0, 5.0),
                    (14.0, 5.0),
                    (15.0, 6.0),
                ],
                stroke,
            );
        }
        "▣" => {
            // Tabler copy-check。
            rect_stroke(7.0, 9.7, 20.7, 20.0, stroke);
            path(
                &[
                    (4.0, 16.7),
                    (3.0, 15.7),
                    (3.0, 6.0),
                    (4.0, 5.0),
                    (14.0, 5.0),
                    (15.0, 6.0),
                ],
                stroke,
            );
            path(&[(11.0, 14.0), (13.0, 16.0), (17.0, 12.0)], stroke);
        }
        "◫" => {
            rect_stroke(7.0, 5.0, 20.0, 17.0, stroke);
            rect_stroke(3.0, 9.0, 16.0, 21.0, stroke);
        }
        "⊘" => {
            rect_stroke(7.0, 5.0, 20.0, 17.0, stroke);
            rect_stroke(3.0, 9.0, 16.0, 21.0, stroke);
            line(4.0, 4.0, 20.0, 20.0, stroke);
        }
        "▢" => rect_stroke(4.0, 4.0, 20.0, 20.0, stroke),
        "▤" => {
            path(&[(13.0, 20.0), (20.0, 13.0)], stroke);
            path(
                &[
                    (13.0, 20.0),
                    (13.0, 14.0),
                    (14.0, 13.0),
                    (20.0, 13.0),
                    (20.0, 6.0),
                    (19.0, 5.0),
                    (7.0, 5.0),
                    (6.0, 6.0),
                    (6.0, 18.0),
                    (7.0, 19.0),
                    (13.0, 19.0),
                ],
                stroke,
            );
        }
        "树" => {
            rect_stroke(9.0, 3.0, 15.0, 8.0, stroke);
            rect_stroke(3.0, 17.0, 9.0, 22.0, stroke);
            rect_stroke(15.0, 17.0, 21.0, 22.0, stroke);
            path(&[(12.0, 8.0), (12.0, 13.0)], stroke);
            path(
                &[(6.0, 17.0), (6.0, 15.0), (18.0, 15.0), (18.0, 17.0)],
                stroke,
            );
            line(12.0, 13.0, 12.0, 15.0, stroke);
        }
        "力" => {
            rect_stroke(4.0, 4.0, 20.0, 20.0, stroke);
            path(
                &[
                    (7.0, 14.0),
                    (10.0, 11.0),
                    (12.0, 13.0),
                    (15.0, 10.0),
                    (17.0, 12.0),
                ],
                stroke,
            );
            circle(7.0, 14.0, 1.1, stroke_thin);
            circle(17.0, 12.0, 1.1, stroke_thin);
        }
        "▨" => {
            rect_stroke(4.0, 4.0, 20.0, 20.0, stroke);
            line(4.0, 10.0, 20.0, 10.0, stroke_thin);
            line(10.0, 4.0, 10.0, 20.0, stroke_thin);
        }
        "✓" => path(&[(4.0, 12.0), (10.0, 18.0), (20.0, 6.0)], stroke),
        "▦" => {
            for x in [4.0, 9.0, 14.0, 19.0] {
                line(x, 4.0, x, 20.0, stroke_thin);
            }
            for y in [4.0, 9.0, 14.0, 19.0] {
                line(4.0, y, 20.0, y, stroke_thin);
            }
        }
        "◉" => {
            rect_stroke(4.0, 5.0, 20.0, 19.0, stroke);
            rect_stroke(9.0, 9.0, 19.0, 17.0, stroke_thin);
            circle(16.0, 13.0, 1.2, stroke);
        }
        "取" => {
            circle(9.0, 9.0, 3.2, stroke);
            path(
                &[
                    (11.5, 11.5),
                    (19.0, 19.0),
                    (16.0, 19.0),
                    (16.0, 16.0),
                    (13.0, 16.0),
                    (13.0, 13.0),
                ],
                stroke,
            );
        }
        "刷" => {
            rect_stroke(5.0, 10.0, 14.0, 19.0, stroke);
            path(
                &[(14.0, 10.0), (18.0, 6.0), (20.0, 8.0), (16.0, 12.0)],
                stroke,
            );
            line(5.0, 19.0, 14.0, 19.0, stroke_thin);
        }
        "清" => {
            path(
                &[(4.0, 15.0), (12.0, 7.0), (20.0, 15.0), (12.0, 23.0)],
                stroke,
            );
            line(12.0, 7.0, 20.0, 15.0, stroke_thin);
        }
        "库" => {
            rect_stroke(4.0, 4.0, 9.0, 20.0, stroke);
            rect_stroke(10.0, 4.0, 15.0, 20.0, stroke);
            path(
                &[(16.0, 5.0), (20.0, 6.0), (18.0, 19.0), (15.0, 18.0)],
                stroke,
            );
        }
        "S" | "P" | "M" | "»" => {
            path(
                &[
                    (6.0, 3.0),
                    (15.0, 3.0),
                    (18.0, 6.0),
                    (18.0, 21.0),
                    (6.0, 21.0),
                    (6.0, 3.0),
                ],
                stroke,
            );
            painter.text(
                p(12.0, 13.0),
                egui::Align2::CENTER_CENTER,
                glyph,
                egui::FontId::proportional(10.0 * s),
                color,
            );
        }
        _ => circle(12.0, 12.0, 6.0, stroke),
    }
}

#[derive(Clone, Copy)]
enum QuickAction {
    Undo,
    Redo,
    Copy,
    Paste,
    FormatPainter,
    Cut,
    Delete,
}

impl QuickAction {
    fn label(self) -> &'static str {
        match self {
            Self::Undo => "撤销",
            Self::Redo => "重做",
            Self::Copy => "复制",
            Self::Paste => "粘贴",
            Self::FormatPainter => "格式刷",
            Self::Cut => "剪切",
            Self::Delete => "删除节点",
        }
    }
}

/// 撤销/重做/复制/粘贴四宫格，只显示图标；复制/粘贴直接用架构图 SVG 资源。
fn history_actions_box(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
) -> Option<QuickAction> {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(QUICK_BOX_W, TYPO_BOX_H),
        egui::Sense::hover(),
    );
    let visuals = ui.visuals();
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, visuals.widgets.inactive.bg_fill);
    painter.rect_stroke(
        rect,
        5.0,
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    let items = [
        (QuickAction::Undo, "undo", Some("arch:arrow-go-back-line")),
        (
            QuickAction::Redo,
            "redo",
            Some("arch:arrow-go-forward-line"),
        ),
        (QuickAction::Copy, "copy", Some("arch:file-copy-line")),
        (QuickAction::Paste, "paste", Some("arch:clipboard-line")),
        (
            QuickAction::FormatPainter,
            "format",
            Some("arch:brush-2-line"),
        ),
        (QuickAction::Cut, "cut", Some("arch:scissors-2-line")),
        (
            QuickAction::Delete,
            "delete",
            Some("arch:delete-bin-4-line"),
        ),
    ];
    let mut action = None;
    let fg = visuals.widgets.active.fg_stroke.color;
    let step = QUICK_BOX_ITEM + QUICK_BOX_GAP;
    let row_y = |row: usize| rect.top() + 14.0 + row as f32 * (QUICK_BOX_ITEM + 4.0);
    for (i, (kind, glyph, svg_key)) in items.iter().enumerate() {
        let row = i / 4;
        let col = i % 4;
        let start_x = rect.left() + 10.0;
        let cell = egui::Rect::from_min_size(
            egui::pos2(start_x + col as f32 * step, row_y(row)),
            egui::vec2(QUICK_BOX_ITEM, QUICK_BOX_ITEM),
        );
        let response = ui.interact(cell, ui.scope_id().with(*glyph), egui::Sense::click());
        let bg = if response.hovered() || response.clicked() {
            visuals.widgets.hovered.bg_fill
        } else {
            egui::Color32::TRANSPARENT
        };
        painter.rect_filled(cell, 4.0, bg);
        painter.rect_stroke(
            cell,
            4.0,
            egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );
        if response.clicked() {
            action = Some(*kind);
        }
        if let Some(key) = svg_key {
            cache.paint_ui(ui, cell, key, QUICK_BOX_ITEM * 0.7, fg);
        } else {
            let icon_rect = egui::Rect::from_center_size(
                cell.center(),
                egui::vec2(QUICK_BOX_ITEM * 0.6, QUICK_BOX_ITEM * 0.6),
            );
            draw_ribbon_icon(&painter, icon_rect, glyph, fg);
        }
        let _ = response.on_hover_text(kind.label());
    }
    action
}

fn paint_ribbon_box(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    glyph: &str,
    label: &str,
    enabled: bool,
    hovered: bool,
) {
    let visuals = ui.visuals();
    let mut fg = visuals.widgets.active.fg_stroke.color;
    if !enabled {
        fg = fg.gamma_multiply(0.45);
    }
    let fill = if hovered && enabled {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let stroke = egui::Stroke::new(
        1.0,
        if enabled {
            visuals.widgets.noninteractive.bg_stroke.color
        } else {
            fg.gamma_multiply(0.5)
        },
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, fill);
    painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);
    let icon_rect = egui::Rect::from_center_size(
        rect.center_top() + egui::vec2(0.0, RIBBON_ICON_H * 0.5),
        egui::vec2(24.0, 24.0),
    );
    draw_ribbon_icon(&painter, icon_rect, glyph, fg);
    let bottom = rect.center_bottom() - egui::vec2(0.0, RIBBON_TEXT_H * 0.5);
    painter.text(
        egui::pos2(rect.left() + 8.0, bottom.y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(10.0),
        fg,
    );
}

fn ribbon_button(ui: &mut egui::Ui, glyph: &str, label: &str, enabled: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H), egui::Sense::click());
    paint_ribbon_box(ui, rect, glyph, label, enabled, response.hovered());
    enabled && response.clicked()
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextStyleIcon {
    Font,
    Size,
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Superscript,
    Subscript,
    Color,
    Direction,
    Align,
    LineHeight,
    Warp,
    List,
    FontSmaller,
    FontLarger,
    ClearStyle,
    Highlight,
}

#[allow(dead_code)]
fn short_font_label(name: &str) -> &'static str {
    match name {
        "思源黑体" => "思源黑",
        "思源宋体" => "思源宋",
        "思源等宽" | "等宽字体" => "等宽",
        "阿里巴巴普惠体" | "阿里普惠体" | "阿里普惠体3" => "阿里",
        "鸿蒙黑体" | "HarmonyOS Sans" => "鸿蒙",
        "MiSans" => "Mi",
        "OPPO Sans" => "OPPO",
        "钉钉进步体" => "进步",
        "抖音美好体" => "美好",
        "未来荧黑" => "荧黑",
        "霞鹜文楷" => "文楷",
        "霞鹜臻楷" => "臻楷",
        "优设标题黑" => "优黑",
        "优设标题圆" => "优圆",
        "站酷快乐体" => "快乐",
        "站酷高端黑" => "高端黑",
        "站酷文艺体" => "文艺",
        "站酷庆科黄油体" => "黄油",
        "站酷小薇LOGO体" => "小薇",
        "得意黑" => "得意",
        "庞门正道标题体" => "庞门",
        "仓耳渔阳体" => "渔阳",
        "荆南麦圆体" => "麦圆",
        "阿里妈妈东方大楷" => "东楷",
        "更纱黑体" => "更纱",
        "一点明体" => "一点",
        "汇文明朝体" => "汇文",
        "朱雀仿宋" => "朱雀",
        _ => "衬线",
    }
}

#[allow(dead_code)]
fn paint_text_style_box(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    icon: TextStyleIcon,
    label: &str,
    active: bool,
    hovered: bool,
    dropdown: bool,
    accent: egui::Color32,
) {
    let visuals = ui.visuals();
    let fg = visuals.widgets.active.fg_stroke.color;
    let bg = if active {
        visuals.selection.bg_fill
    } else if hovered {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let stroke = egui::Stroke::new(
        1.0,
        if active {
            fg
        } else {
            visuals.widgets.noninteractive.bg_stroke.color
        },
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, bg);
    painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);

    let icon_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(5.0, 2.0),
        egui::vec2(rect.width() - 10.0, RIBBON_ICON_H - 4.0),
    );
    let s = icon_rect.width() / 24.0;
    let ip = |x: f32, y: f32| egui::pos2(icon_rect.left() + x * s, icon_rect.top() + y * s);
    let istroke = egui::Stroke::new(1.8 * s / 1.6, fg);
    let istroke_thin = egui::Stroke::new(1.4 * s / 1.6, fg);
    let iseg = |x1: f32, y1: f32, x2: f32, y2: f32, st: egui::Stroke| {
        painter.line_segment([ip(x1, y1), ip(x2, y2)], st);
    };
    let ipath = |pts: &[(f32, f32)], st: egui::Stroke| {
        for pair in pts.windows(2) {
            painter.line_segment([ip(pair[0].0, pair[0].1), ip(pair[1].0, pair[1].1)], st);
        }
    };
    match icon {
        TextStyleIcon::Font => {
            iseg(7.0, 20.0, 7.0, 8.0, istroke);
            ipath(
                &[
                    (7.0, 8.0),
                    (9.0, 5.0),
                    (13.0, 4.0),
                    (17.0, 5.0),
                    (17.0, 8.0),
                ],
                istroke,
            );
            iseg(7.0, 13.0, 17.0, 13.0, istroke);
        }
        TextStyleIcon::Size => {
            ipath(&[(3.0, 7.0), (3.0, 5.0), (16.0, 5.0), (16.0, 7.0)], istroke);
            iseg(10.0, 5.0, 10.0, 19.0, istroke);
            iseg(8.0, 19.0, 12.0, 19.0, istroke);
            ipath(
                &[(15.0, 14.0), (15.0, 13.0), (21.0, 13.0), (21.0, 14.0)],
                istroke,
            );
            iseg(18.0, 13.0, 18.0, 20.0, istroke);
            iseg(17.0, 20.0, 19.0, 20.0, istroke);
        }
        TextStyleIcon::Bold => {
            ipath(
                &[
                    (7.0, 5.0),
                    (13.0, 5.0),
                    (16.0, 7.0),
                    (16.0, 10.0),
                    (13.0, 12.0),
                    (7.0, 12.0),
                    (7.0, 5.0),
                ],
                istroke,
            );
            ipath(
                &[
                    (13.0, 12.0),
                    (16.0, 13.0),
                    (17.0, 16.0),
                    (14.0, 19.0),
                    (7.0, 19.0),
                    (7.0, 12.0),
                ],
                istroke,
            );
        }
        TextStyleIcon::Italic => {
            iseg(11.0, 5.0, 17.0, 5.0, istroke);
            iseg(7.0, 19.0, 13.0, 19.0, istroke);
            iseg(14.0, 5.0, 10.0, 19.0, istroke);
        }
        TextStyleIcon::Underline => {
            ipath(
                &[
                    (7.0, 5.0),
                    (7.0, 10.0),
                    (9.0, 14.0),
                    (12.0, 15.0),
                    (15.0, 14.0),
                    (17.0, 10.0),
                    (17.0, 5.0),
                ],
                istroke,
            );
            iseg(5.0, 19.0, 19.0, 19.0, istroke);
        }
        TextStyleIcon::Strikethrough => {
            iseg(5.0, 12.0, 19.0, 12.0, istroke);
            ipath(
                &[
                    (16.0, 6.5),
                    (12.0, 5.0),
                    (11.0, 5.0),
                    (7.5, 8.5),
                    (11.0, 12.0),
                    (13.0, 12.0),
                    (16.5, 15.5),
                    (13.0, 19.0),
                    (11.5, 19.0),
                    (7.5, 17.5),
                ],
                istroke,
            );
        }
        TextStyleIcon::Superscript => {
            iseg(5.0, 7.0, 13.0, 17.0, istroke);
            iseg(13.0, 7.0, 5.0, 17.0, istroke);
            ipath(
                &[
                    (17.0, 11.0),
                    (21.0, 11.0),
                    (20.0, 9.0),
                    (17.5, 7.0),
                    (17.0, 7.0),
                    (21.0, 7.0),
                ],
                istroke_thin,
            );
        }
        TextStyleIcon::Subscript => {
            iseg(5.0, 7.0, 13.0, 17.0, istroke);
            iseg(13.0, 7.0, 5.0, 17.0, istroke);
            ipath(
                &[
                    (17.0, 20.0),
                    (21.0, 20.0),
                    (20.0, 18.0),
                    (17.5, 16.0),
                    (17.0, 16.0),
                    (21.0, 16.0),
                ],
                istroke_thin,
            );
        }
        TextStyleIcon::Color => {
            ipath(
                &[
                    (12.0, 21.0),
                    (7.0, 18.0),
                    (4.0, 13.0),
                    (5.0, 7.0),
                    (10.0, 3.0),
                    (17.0, 4.0),
                    (21.0, 9.0),
                    (20.0, 15.0),
                    (17.0, 18.0),
                    (13.0, 18.0),
                ],
                istroke,
            );
            painter.circle_filled(ip(8.0, 11.0), 1.2 * s, accent);
            painter.circle_filled(ip(12.0, 8.0), 1.2 * s, accent);
            painter.circle_filled(ip(17.0, 11.0), 1.2 * s, accent);
        }
        TextStyleIcon::Direction => {
            iseg(5.0, 20.0, 19.0, 20.0, istroke);
            ipath(&[(17.0, 24.0), (19.0, 20.0), (17.0, 18.0)], istroke);
            ipath(
                &[
                    (16.0, 4.0),
                    (10.0, 4.0),
                    (9.5, 6.0),
                    (10.0, 8.0),
                    (14.0, 8.0),
                ],
                istroke,
            );
            iseg(14.0, 15.0, 14.0, 4.0, istroke_thin);
            iseg(10.0, 15.0, 10.0, 4.0, istroke_thin);
        }
        TextStyleIcon::Align => {
            iseg(4.0, 6.0, 20.0, 6.0, istroke);
            iseg(4.0, 12.0, 14.0, 12.0, istroke);
            iseg(4.0, 18.0, 18.0, 18.0, istroke);
        }
        TextStyleIcon::LineHeight => {
            // RemixIcon line-height：左侧上下箭头 + 右侧三条行线。
            iseg(11.0, 5.0, 21.0, 5.0, istroke);
            iseg(9.0, 12.0, 21.0, 12.0, istroke);
            iseg(11.0, 19.0, 21.0, 19.0, istroke);
            ipath(&[(1.0, 7.0), (5.0, 3.0), (9.0, 7.0)], istroke);
            iseg(5.0, 3.0, 5.0, 11.0, istroke);
            ipath(&[(1.0, 17.0), (5.0, 21.0), (9.0, 17.0)], istroke);
            iseg(5.0, 13.0, 5.0, 21.0, istroke);
        }
        TextStyleIcon::Warp => {
            iseg(5.0, 4.0, 15.0, 4.0, istroke);
            iseg(10.0, 4.0, 10.0, 13.0, istroke);
            ipath(
                &[
                    (4.0, 17.0),
                    (6.0, 20.0),
                    (10.0, 21.0),
                    (14.0, 20.0),
                    (17.0, 17.0),
                ],
                istroke_thin,
            );
            ipath(&[(17.0, 17.0), (17.0, 13.0), (13.0, 13.0)], istroke_thin);
        }
        TextStyleIcon::List => {
            for y in [5.0, 12.0, 19.0] {
                painter.circle_stroke(ip(4.5, y), 1.5 * s, istroke_thin);
                iseg(9.0, y, 21.0, y, istroke_thin);
            }
        }
        TextStyleIcon::FontSmaller => {
            painter.text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "A-",
                egui::FontId::proportional(11.0),
                fg,
            );
        }
        TextStyleIcon::FontLarger => {
            painter.text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "A+",
                egui::FontId::proportional(11.0),
                fg,
            );
        }
        TextStyleIcon::ClearStyle => {
            painter.text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(14.0),
                fg,
            );
            iseg(6.0, 19.0, 18.0, 5.0, istroke);
        }
        TextStyleIcon::Highlight => {
            painter.text(
                icon_rect.center() - egui::vec2(0.0, 2.0),
                egui::Align2::CENTER_CENTER,
                "A",
                egui::FontId::proportional(14.0),
                fg,
            );
            painter.rect_filled(
                egui::Rect::from_min_size(ip(4.0, 17.0), egui::vec2(16.0, 4.0)),
                1.0,
                accent,
            );
        }
    }
    let bottom = rect.center_bottom() - egui::vec2(0.0, RIBBON_TEXT_H * 0.5);
    if dropdown {
        painter.text(
            egui::pos2(rect.left() + 8.0, bottom.y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(10.0),
            fg,
        );
        paint_dropdown_caret(&painter, egui::pos2(rect.right() - 9.0, bottom.y), fg);
    } else {
        painter.text(
            egui::pos2(rect.left() + 8.0, bottom.y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(10.0),
            fg,
        );
        if active {
            painter.circle_filled(egui::pos2(rect.right() - 8.0, bottom.y), 2.5, fg);
        }
    }
}

#[allow(dead_code)]
fn style_toggle_button(
    ui: &mut egui::Ui,
    icon: TextStyleIcon,
    label: &str,
    active: bool,
    accent: egui::Color32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H), egui::Sense::click());
    paint_text_style_box(
        ui,
        rect,
        icon,
        label,
        active,
        response.hovered(),
        false,
        accent,
    );
    response
}

#[allow(dead_code)]
fn style_menu_button<R>(
    ui: &mut egui::Ui,
    icon: TextStyleIcon,
    label: &str,
    active: bool,
    accent: egui::Color32,
    id_salt: &'static str,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id_salt, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("")
                    .min_size(egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H))
                    .frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    paint_text_style_box(
        ui,
        response.rect,
        icon,
        label,
        active,
        response.hovered(),
        true,
        accent,
    );
    (response, inner)
}

fn draw_mini_style_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: TextStyleIcon,
    color: egui::Color32,
    accent: egui::Color32,
) {
    let s = rect.width() / 16.0;
    let font = |text: &str, size: f32| {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size * s),
            color,
        );
    };
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
        painter.line_segment(
            [
                egui::pos2(rect.left() + x1 * s, rect.top() + y1 * s),
                egui::pos2(rect.left() + x2 * s, rect.top() + y2 * s),
            ],
            egui::Stroke::new(1.2 * s, color),
        );
    };
    match icon {
        TextStyleIcon::Bold => font("B", 13.0),
        TextStyleIcon::Italic => font("I", 13.0),
        TextStyleIcon::Underline => {
            font("U", 12.0);
            line(3.0, 14.0, 13.0, 14.0);
        }
        TextStyleIcon::Strikethrough => {
            font("S", 12.0);
            line(3.0, 8.0, 13.0, 8.0);
        }
        TextStyleIcon::Superscript => font("x²", 11.0),
        TextStyleIcon::Subscript => font("x₂", 11.0),
        TextStyleIcon::ClearStyle => {
            font("T", 13.0);
            line(3.0, 13.0, 13.0, 3.0);
        }
        TextStyleIcon::Warp => font("T~", 11.0),
        TextStyleIcon::LineHeight => {
            line(2.0, 2.0, 14.0, 2.0);
            line(2.0, 8.0, 14.0, 8.0);
            line(2.0, 14.0, 14.0, 14.0);
        }
        TextStyleIcon::List => {
            for y in [3.0, 8.0, 13.0] {
                painter.circle_filled(
                    egui::pos2(rect.left() + 2.5 * s, rect.top() + y * s),
                    1.0 * s,
                    color,
                );
                line(5.0, y, 14.0, y);
            }
        }
        TextStyleIcon::Color => {
            font("A", 12.0);
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 4.0 * s, rect.bottom() - 3.0 * s),
                    egui::vec2(8.0 * s, 2.0 * s),
                ),
                0.0,
                accent,
            );
        }
        TextStyleIcon::Highlight => {
            font("A", 12.0);
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0 * s, rect.bottom() - 4.0 * s),
                    egui::vec2(12.0 * s, 3.0 * s),
                ),
                0.0,
                accent,
            );
        }
        TextStyleIcon::FontSmaller => font("A-", 11.0),
        TextStyleIcon::FontLarger => font("A+", 11.0),
        _ => font("A", 12.0),
    }
}

fn mini_style_button(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    icon: TextStyleIcon,
    tooltip: &str,
    active: bool,
    accent: egui::Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    let visuals = ui.visuals();
    let bg = if active || response.hovered() || response.clicked() {
        TYPO_TILE_ACTIVE
    } else {
        TYPO_TILE_BG
    };
    let fg = visuals.widgets.active.fg_stroke.color;
    let stroke_color = visuals.widgets.noninteractive.bg_stroke.color;
    let icon_rect = rect.shrink(2.0);
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, stroke_color),
        egui::StrokeKind::Inside,
    );
    if icon == TextStyleIcon::Italic {
        cache.paint_ui(
            ui,
            icon_rect,
            "arch:italic",
            icon_rect.width().min(icon_rect.height()),
            fg,
        );
    } else {
        draw_mini_style_icon(&painter, rect.shrink(1.0), icon, fg, accent);
    }
    response.on_hover_text(tooltip)
}

fn color_swatch(ui: &mut egui::Ui, color: egui::Color32, size: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let rgba = color.to_array();
    let opaque = egui::Color32::from_rgb(rgba[0], rgba[1], rgba[2]);
    ui.painter().rect_filled(rect, 2.0, opaque);
    ui.painter().rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(180)),
        egui::StrokeKind::Inside,
    );
    response.clicked()
}

fn remember_color(recent: &mut Vec<egui::Color32>, color: egui::Color32) {
    recent.retain(|c| *c != color);
    recent.insert(0, color);
    recent.truncate(5);
}

fn apply_font_color(
    color: &mut egui::Color32,
    recent: &mut Vec<egui::Color32>,
    picked: egui::Color32,
) {
    let rgba = picked.to_array();
    *color = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], color.a());
    remember_color(recent, *color);
}

fn hsv_color(h: f32, s: f32, v: f32) -> egui::Color32 {
    let h = h.rem_euclid(1.0) * 6.0;
    let sector = h.floor() as i32;
    let f = h - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match sector {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    egui::Color32::from_rgb(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    )
}

fn font_color_picker(
    ui: &mut egui::Ui,
    color: &mut egui::Color32,
    recent: &mut Vec<egui::Color32>,
) {
    if recent.is_empty() {
        recent.extend([
            egui::Color32::from_rgb(0xF4, 0x43, 0x36),
            egui::Color32::from_rgb(0x8A, 0x4B, 0xC8),
            egui::Color32::from_rgb(0x2F, 0x5C, 0xD9),
            egui::Color32::from_rgb(0x27, 0xB6, 0xD6),
            egui::Color32::from_rgb(0xA8, 0xE0, 0xE8),
        ]);
    }
    ui.set_width(244.0);
    ui.horizontal(|ui| {
        ui.strong("字体颜色");
        ui.add_space(4.0);
        let _ = ui.button("⌖").on_hover_text("固定颜色面板");
    });
    ui.separator();

    ui.label("最近使用颜色");
    ui.horizontal(|ui| {
        for swatch in recent.clone() {
            if color_swatch(ui, swatch, 20.0) {
                apply_font_color(color, recent, swatch);
            }
        }
    });

    ui.separator();
    ui.label("常用色板");
    for row in 0..6 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for col in 0..12 {
                let swatch = if row == 0 {
                    let gray = 255 - col as u8 * 21;
                    egui::Color32::from_rgb(gray, gray, gray)
                } else {
                    let h = col as f32 / 12.0;
                    let s = match row {
                        1 => 0.30,
                        2 => 0.55,
                        3 => 0.80,
                        4 => 1.0,
                        _ => 1.0,
                    };
                    let v = if row == 5 { 0.72 } else { 1.0 };
                    hsv_color(h, s, v)
                };
                if color_swatch(ui, swatch, 15.0) {
                    apply_font_color(color, recent, swatch);
                }
            }
        });
    }

    ui.separator();
    ui.label("标准颜色");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        for swatch in [
            egui::Color32::from_rgb(0xE5, 0x1B, 0x1B),
            egui::Color32::from_rgb(0xF5, 0x6B, 0x00),
            egui::Color32::from_rgb(0xFF, 0xC1, 0x07),
            egui::Color32::from_rgb(0x9C, 0xD0, 0x15),
            egui::Color32::from_rgb(0x1D, 0xC2, 0x6A),
            egui::Color32::from_rgb(0x0D, 0xC1, 0xB5),
            egui::Color32::from_rgb(0x19, 0x76, 0xD2),
            egui::Color32::from_rgb(0x22, 0x3B, 0xA8),
            egui::Color32::from_rgb(0x61, 0x35, 0xB4),
            egui::Color32::from_rgb(0xC2, 0x1D, 0x75),
        ] {
            if color_swatch(ui, swatch, 18.0) {
                apply_font_color(color, recent, swatch);
            }
        }
    });

    ui.separator();
    for label in ["更多颜色", "取色器"] {
        ui.collapsing(label, |ui| {
            ui.spacing_mut().slider_width = 220.0;
            egui::color_picker::color_picker_color32(
                ui,
                color,
                egui::color_picker::Alpha::OnlyBlend,
            );
            remember_color(recent, *color);
        });
    }

    ui.separator();
    ui.horizontal(|ui| {
        ui.label("透明度");
        let mut alpha = color.a();
        ui.add(egui::Slider::new(&mut alpha, 0..=255));
        ui.add(egui::DragValue::new(&mut alpha).speed(1.0));
        let rgba = color.to_array();
        *color = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], alpha);
    });
}

fn mini_font_color_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    color: egui::Color32,
    size: egui::Vec2,
    tint: egui::Color32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let split = rect.left() + rect.width() * 0.72;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    let right_bg = if response.hovered() || response.clicked() {
        TYPO_ALIGN_ACTIVE
    } else {
        TYPO_FAMILY_BG
    };
    let painter = ui.painter();
    painter.rect_filled(left, 3.0, TYPO_FAMILY_BG);
    painter.rect_filled(right, 3.0, right_bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(210)),
        egui::StrokeKind::Inside,
    );
    let glyph_bar = left.shrink(3.0);
    painter.text(
        egui::pos2(glyph_bar.center().x, rect.top() + 8.0),
        egui::Align2::CENTER_CENTER,
        "A",
        egui::FontId::proportional(13.0),
        tint,
    );
    painter.line_segment(
        [
            egui::pos2(glyph_bar.left(), rect.top() + 16.0),
            egui::pos2(glyph_bar.right(), rect.top() + 16.0),
        ],
        egui::Stroke::new(3.0, color),
    );
    let caret = 10.0;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(right.center(), egui::vec2(caret, caret)),
        "arch:arrow-down-s-line",
        caret,
        tint,
    );
    (response.on_hover_text("字体颜色"), inner)
}

fn mini_split_icon_menu_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    icon_key: &'static str,
    tooltip: &str,
    size: egui::Vec2,
    tint: egui::Color32,
    left_bg: egui::Color32,
    active_bg: egui::Color32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let split = rect.left() + rect.width() * 0.72;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    let right_bg = if response.hovered() || response.clicked() {
        active_bg
    } else {
        TYPO_TILE_BG
    };
    let painter = ui.painter();
    painter.rect_filled(left, 3.0, left_bg);
    painter.rect_filled(right, 3.0, right_bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(210)),
        egui::StrokeKind::Inside,
    );
    let icon = (size.y * 0.72).min(17.0);
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(
            egui::pos2(left.left() + left.width() * 0.5, rect.center().y),
            egui::vec2(icon, icon),
        ),
        icon_key,
        icon,
        tint,
    );
    let caret = 10.0;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(right.center(), egui::vec2(caret, caret)),
        "arch:arrow-down-s-line",
        caret,
        tint,
    );
    (response.on_hover_text(tooltip), inner)
}

fn mini_split_menu_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    label: &str,
    tooltip: &'static str,
    size: egui::Vec2,
    label_color: egui::Color32,
    left_bg: egui::Color32,
    label_font_size: f32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let split = rect.left() + rect.width() * 0.7;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    let right_bg = if response.hovered() || response.clicked() {
        TYPO_TILE_ACTIVE
    } else {
        TYPO_TILE_BG
    };
    let painter = ui.painter();
    painter.rect_filled(left, 3.0, left_bg);
    painter.rect_filled(right, 3.0, right_bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(210)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        egui::pos2(left.left() + 6.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(label_font_size),
        label_color,
    );
    let caret = 10.0;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(right.center(), egui::vec2(caret, caret)),
        "arch:arrow-down-s-line",
        caret,
        label_color,
    );
    (response.on_hover_text(tooltip), inner)
}

impl ArchitectureDialog {
    /// 画布左侧的可折叠图形库；点击插入或拖到画布，状态写在 self.drag_preset。
    fn draw_shape_library(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        ui.label(
            egui::RichText::new("点击插入，或直接拖到画布指定位置")
                .small()
                .weak(),
        );
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("architecture_library_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for category in shape_library(style) {
                    egui::CollapsingHeader::new(category.name)
                        .default_open(
                            category.name == "基础图形" || category.name == "Flowchart 流程图",
                        )
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);
                            ui.horizontal_wrapped(|ui| {
                                for item in category.items {
                                    let button = ui.add_sized(
                                        egui::vec2(34.0, 30.0),
                                        egui::Button::new("")
                                            .frame(false)
                                            .sense(egui::Sense::click_and_drag()),
                                    );
                                    draw_shape_icon(ui, button.rect, item.icon, item.stroke);
                                    let button = button.on_hover_text(format!(
                                        "{}（点击插入 / 拖到画布）",
                                        item.label
                                    ));
                                    if button.clicked() {
                                        self.canvas.add_preset_node(
                                            &mut self.graph,
                                            item.text,
                                            item.shape,
                                            item.size,
                                            preset_style(item),
                                        );
                                    }
                                    if button.drag_started() {
                                        self.drag_preset = Some(item);
                                    }
                                }
                            });
                        });
                }
            });
    }

    /// 标签下方的 Ribbon 功能行：图形化按钮 + 中文标签，和主工具栏同一视觉语言。
    fn draw_ribbon(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
        export_status: &mut Option<String>,
    ) {
        let button_count = match self.ribbon_tab {
            0 => 8,
            1 => 1 + markd_ui_architecture::TemplateKind::all().len(),
            2 => 7,
            3 => 4,
            _ => 0,
        };
        let row_width = if self.ribbon_tab == 0 {
            QUICK_BOX_W
                + TYPO_BOX_W
                + button_count.saturating_sub(2) as f32 * RIBBON_BOX_W
                + button_count.saturating_sub(1) as f32 * RIBBON_GAP
        } else {
            button_count as f32 * RIBBON_BOX_W + button_count.saturating_sub(1) as f32 * RIBBON_GAP
        };
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - row_width).max(0.0) * 0.5);
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, RIBBON_BOX_H + 4.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);
                    match self.ribbon_tab {
                        0 => {
                            if let Some(action) =
                                history_actions_box(ui, &mut self.icon_cache)
                            {
                                match action {
                                    QuickAction::Undo => {
                                        self.canvas.undo(&mut self.graph);
                                    }
                                    QuickAction::Redo => {
                                        self.canvas.redo(&mut self.graph);
                                    }
                                    QuickAction::Copy => {
                                        self.canvas.copy_selection(&self.graph);
                                    }
                                    QuickAction::Paste => {
                                        self.canvas.paste_at_view_center(&mut self.graph);
                                    }
                                    QuickAction::FormatPainter => {
                                        let ids: Vec<_> =
                                            self.canvas.selected_nodes.iter().copied().collect();
                                        if let Some(style) = self.format_brush.take() {
                                            if !ids.is_empty() {
                                                self.canvas.push_history(&self.graph);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        node.style = style.clone();
                                                    }
                                                }
                                            }
                                        } else if let Some(id) = ids.first() {
                                            self.format_brush =
                                                self.graph.node(*id).map(|node| node.style.clone());
                                        }
                                    }
                                    QuickAction::Cut => {
                                        if self.canvas.copy_selection(&self.graph) {
                                            self.canvas.delete_selected_nodes(&mut self.graph);
                                        }
                                    }
                                    QuickAction::Delete => {
                                        self.canvas.delete_selected_nodes(&mut self.graph);
                                    }
                                }
                            }
                            self.draw_typography_box(ui, style);
                            let has_selection = !self.canvas.selected_nodes.is_empty();
                            if ribbon_button(ui, "◫", "分组", has_selection) {
                                self.canvas.group_selection(&mut self.graph);
                            }
                            if ribbon_button(ui, "⊘", "取消分组", true) {
                                self.canvas.ungroup_selected(&mut self.graph);
                            }
                            if ribbon_button(ui, "▢", "背景框", true) {
                                self.canvas.add_frame_at_center(
                                    &mut self.graph,
                                    markd_ui_architecture::FrameKind::Region,
                                    "区域",
                                );
                            }
                            if ribbon_button(ui, "▤", "便签", true) {
                                self.canvas.add_frame_at_center(
                                    &mut self.graph,
                                    markd_ui_architecture::FrameKind::Sticky,
                                    "便签",
                                );
                            }
                            if ribbon_button(ui, "树", "树形布局", true) {
                                self.canvas.apply_layout(
                                    &mut self.graph,
                                    markd_ui_architecture::LayoutMode::Tree,
                                );
                            }
                            if ribbon_button(ui, "力", "力导向布局", true) {
                                self.canvas.apply_layout(
                                    &mut self.graph,
                                    markd_ui_architecture::LayoutMode::Force,
                                );
                            }
                        }
                        1 => {
                            if ribbon_button(ui, "库", "打开图形库", true) {
                                self.library_open = true;
                            }
                            for template in markd_ui_architecture::TemplateKind::all() {
                                if ribbon_button(ui, "▦", template.label(), true) {
                                    self.canvas.apply_template(&mut self.graph, template);
                                }
                            }
                        }
                        2 => {
                            if ribbon_button(ui, "▨", self.canvas.background.label(), true) {
                                self.canvas.background = self.canvas.background.next();
                            }
                            if ribbon_button(ui, "✓", "智能对齐吸附", true) {
                                self.canvas.snap_enabled = !self.canvas.snap_enabled;
                            }
                            if ribbon_button(ui, "▦", "网格吸附", true) {
                                self.canvas.grid_snap_enabled = !self.canvas.grid_snap_enabled;
                            }
                            if ribbon_button(ui, "◉", "显示小地图", true) {
                                self.canvas.minimap_open = !self.canvas.minimap_open;
                            }
                            if ribbon_button(ui, "取", "取样式", true) {
                                self.canvas.copy_style_from_selection(&self.graph);
                            }
                            if ribbon_button(ui, "刷", "刷样式", true) {
                                self.canvas.apply_style_brush(&mut self.graph);
                            }
                            if ribbon_button(ui, "清", "清样式", true) {
                                self.canvas.clear_node_style(&mut self.graph);
                            }
                        }
                        3 => {
                            let svg = self.graph.to_svg(style, true);
                            if ribbon_button(ui, "S", "导出 SVG", true) {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("architecture.svg")
                                    .add_filter("SVG", &["svg"])
                                    .save_file()
                                {
                                    *export_status =
                                        Some(match std::fs::write(&path, svg.as_bytes()) {
                                            Ok(()) => format!("已导出 SVG：{}", path.display()),
                                            Err(err) => format!("导出 SVG 失败：{err}"),
                                        });
                                }
                            }
                            if ribbon_button(ui, "P", "导出 PNG", true) {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("architecture.png")
                                    .add_filter("PNG", &["png"])
                                    .save_file()
                                {
                                    let result = markd_ui_architecture::export_png(&svg, 2.0)
                                        .and_then(|bytes| std::fs::write(&path, bytes).ok());
                                    *export_status = Some(match result {
                                        Some(()) => format!("已导出 PNG：{}", path.display()),
                                        None => "导出 PNG 失败：无法渲染".to_string(),
                                    });
                                }
                            }
                            if ribbon_button(ui, "M", "导出源码", true) {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("architecture.md")
                                    .add_filter("Markdown", &["md"])
                                    .save_file()
                                {
                                    let source = format!(
                                        "```architecture\n{}\n```\n",
                                        self.graph.to_source()
                                    );
                                    *export_status =
                                        Some(match std::fs::write(&path, source.as_bytes()) {
                                            Ok(()) => format!("已导出源码：{}", path.display()),
                                            Err(err) => format!("导出源码失败：{err}"),
                                        });
                                }
                            }
                            if ribbon_button(ui, "»", "导出 Mermaid", true) {
                                self.mermaid_text = self.graph.to_mermaid();
                            }
                        }
                        _ => {}
                    }
                },
            );
        });
    }

    fn selected_style_nodes(&self) -> Vec<markd_ui_architecture::NodeId> {
        let mut ids: Vec<_> = self.canvas.selected_nodes.iter().copied().collect();
        if ids.is_empty() {
            if let Some(id) = self.canvas.selected {
                ids.push(id);
            }
        }
        ids
    }

    fn apply_text_style<F>(&mut self, mutate: F)
    where
        F: FnOnce(&mut markd_ui_architecture::NodeStyleOverride),
    {
        let ids = self.selected_style_nodes();
        let Some(first) = ids
            .first()
            .and_then(|id| self.graph.node(*id))
            .map(|node| node.style.clone())
        else {
            return;
        };
        let mut next = first.clone();
        mutate(&mut next);
        if next == first {
            return;
        }
        self.canvas.push_history(&self.graph);
        for id in ids {
            if let Some(node) = self.graph.node_mut(id) {
                node.style = next.clone();
            }
        }
    }

    /// 字体与段落组合盒子：上排基础格式，下排文本样式。
    fn draw_typography_box(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        use markd_ui_architecture::{ListStyle, TextAlignH, TextAlignV, TextWarp};

        let first = self
            .selected_style_nodes()
            .first()
            .and_then(|id| self.graph.node(*id))
            .cloned();
        let accent = style.selection;
        let menu_fg = ui.visuals().widgets.active.fg_stroke.color;
        let fonts = [
            "阿里巴巴普惠体",
            "思源黑体",
            "思源宋体",
            "思源等宽",
            "阿里普惠体3",
            "鸿蒙黑体",
            "MiSans",
            "OPPO Sans",
            "霞鹜文楷",
            "站酷快乐体",
            "站酷高端黑",
            "得意黑",
            "庞门正道标题体",
            "HarmonyOS Sans",
            "钉钉进步体",
            "抖音美好体",
            "未来荧黑",
            "优设标题黑",
            "优设标题圆",
            "站酷文艺体",
            "站酷庆科黄油体",
            "站酷小薇LOGO体",
            "仓耳渔阳体",
            "荆南麦圆体",
            "阿里妈妈东方大楷",
            "霞鹜臻楷",
            "更纱黑体",
            "一点明体",
            "汇文明朝体",
            "朱雀仿宋",
            "等宽字体",
            "衬线字体",
        ];
        let mut family = first
            .as_ref()
            .and_then(|n| n.style.font_family.clone())
            .unwrap_or_else(|| "阿里巴巴普惠体".to_string());
        let family_before = family.clone();
        let family_label = family.clone();
        let mut font_size = first
            .as_ref()
            .and_then(|n| n.style.font_size)
            .unwrap_or(style.font_size);
        let size_before = font_size;
        let mut color = first
            .as_ref()
            .and_then(|n| n.style.text_color)
            .unwrap_or(style.text);
        let color_before = color;
        let mut bold = first.as_ref().and_then(|n| n.style.bold).unwrap_or(false);
        let bold_before = bold;
        let mut italic = first.as_ref().and_then(|n| n.style.italic).unwrap_or(false);
        let italic_before = italic;
        let mut underline = first
            .as_ref()
            .and_then(|n| n.style.underline)
            .unwrap_or(false);
        let underline_before = underline;
        let mut strike = first
            .as_ref()
            .and_then(|n| n.style.strikethrough)
            .unwrap_or(false);
        let strike_before = strike;
        let mut sup = first
            .as_ref()
            .and_then(|n| n.style.superscript)
            .unwrap_or(false);
        let sup_before = sup;
        let mut sub = first
            .as_ref()
            .and_then(|n| n.style.subscript)
            .unwrap_or(false);
        let sub_before = sub;
        let mut line_height = first
            .as_ref()
            .and_then(|n| n.style.line_height)
            .unwrap_or(1.25);
        let line_before = line_height;
        let mut letter_spacing = first
            .as_ref()
            .and_then(|n| n.style.letter_spacing)
            .unwrap_or(0.0);
        let spacing_before = letter_spacing;
        let mut list_style = first
            .as_ref()
            .and_then(|n| n.style.list_style)
            .unwrap_or(ListStyle::None);
        let list_before = list_style;
        let mut warp = first
            .as_ref()
            .and_then(|n| n.style.text_warp)
            .unwrap_or(TextWarp::None);
        let warp_before = warp;
        let align_labels = [
            TextAlignH::Left.label(),
            TextAlignH::Center.label(),
            TextAlignH::Right.label(),
            TextAlignV::Top.label(),
            TextAlignV::Center.label(),
            TextAlignV::Bottom.label(),
        ];
        let current_align = first.as_ref().and_then(|n| {
            n.style
                .h_align
                .map(TextAlignH::label)
                .or_else(|| n.style.v_align.map(TextAlignV::label))
        });
        let mut align = 0usize;
        if let Some(current) = current_align {
            if let Some(i) = align_labels.iter().position(|v| *v == current) {
                align = i;
            }
        }
        let align_before = align;
        let mut size_delta = 0i32;

        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(TYPO_BOX_W, TYPO_BOX_H), egui::Sense::hover());
        let visuals = ui.visuals();
        let painter = ui.painter();
        painter.rect_filled(rect, 6.0, visuals.widgets.inactive.bg_fill);
        painter.rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );
        let mut box_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink(10.0))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        box_ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        box_ui.add_space(4.0);
        box_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 2.0);
            mini_split_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_family",
                family_label.as_str(),
                "字体类型",
                egui::vec2(TYPO_FAMILY_W, 24.0),
                menu_fg,
                TYPO_FAMILY_BG,
                12.5,
                |ui| {
                    ui.set_width(TYPO_FAMILY_W);
                    for name in fonts {
                        ui.selectable_value(&mut family, name.to_string(), name);
                    }
                },
            );
            mini_split_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_size",
                &format!("{}", font_size.round() as i32),
                "字号",
                egui::vec2(76.0, 24.0),
                menu_fg,
                TYPO_TILE_BG,
                11.0,
                |ui| {
                    for size in [13.0_f32, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0] {
                        ui.selectable_value(&mut font_size, size, format!("{}px", size as i32));
                    }
                },
            );
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::FontSmaller, "缩小字号", false, accent)
                .clicked()
            {
                size_delta -= 1;
            }
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::FontLarger, "放大字号", false, accent).clicked()
            {
                size_delta += 1;
            }
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_align",
                "arch:align-left",
                "对齐方式",
                egui::vec2(36.0, 24.0),
                menu_fg,
                TYPO_FAMILY_BG,
                TYPO_ALIGN_ACTIVE,
                |ui| {
                    for (i, label) in align_labels.iter().enumerate() {
                        ui.selectable_value(&mut align, i, *label);
                    }
                },
            );
        });
        box_ui.add_space(4.0);
        box_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::Bold, "加粗", bold, accent).clicked() {
                bold = !bold;
            }
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::Italic, "斜体", italic, accent).clicked() {
                italic = !italic;
            }
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::Underline, "下划线", underline, accent)
                .clicked()
            {
                underline = !underline;
            }
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::Strikethrough, "删除线", strike, accent)
                .clicked()
            {
                strike = !strike;
            }
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::Superscript, "上标", sup, accent).clicked() {
                sup = !sup;
            }
            if mini_style_button(ui, &mut self.icon_cache,TextStyleIcon::Subscript, "下标", sub, accent).clicked() {
                sub = !sub;
            }
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_spacing",
                "arch:line-height",
                "间距",
                egui::vec2(36.0, 24.0),
                menu_fg,
                TYPO_TILE_BG,
                TYPO_TILE_ACTIVE,
                |ui| {
                    ui.set_width(220.0);
                    ui.label("行间距");
                    let mut percent = line_height * 100.0;
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut percent, 80.0..=300.0).suffix("%"));
                        ui.add(egui::DragValue::new(&mut percent).speed(1.0).suffix("%"));
                    });
                    line_height = (percent / 100.0).clamp(0.8, 3.0);
                    ui.separator();
                    ui.label("字间距");
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut letter_spacing, -5.0..=20.0).suffix("px"));
                        ui.add(
                            egui::DragValue::new(&mut letter_spacing)
                                .speed(0.1)
                                .suffix("px"),
                        );
                    });
                },
            );
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_list",
                "arch:list-unordered",
                "引用",
                egui::vec2(36.0, 24.0),
                menu_fg,
                TYPO_TILE_BG,
                TYPO_TILE_ACTIVE,
                |ui| {
                    ui.set_width(220.0);
                    ui.label("形状符号");
                    for value in [
                        ListStyle::None,
                        ListStyle::Bullet,
                        ListStyle::CircleBullet,
                        ListStyle::SquareBullet,
                    ] {
                        ui.selectable_value(&mut list_style, value, value.label());
                    }
                    ui.separator();
                    ui.label("数字符号");
                    for value in [
                        ListStyle::DecimalDot,
                        ListStyle::DecimalParen,
                        ListStyle::DecimalRightParen,
                        ListStyle::UpperRomanDot,
                        ListStyle::UpperRomanParen,
                        ListStyle::UpperRomanRightParen,
                        ListStyle::LowerRomanDot,
                        ListStyle::LowerRomanParen,
                        ListStyle::LowerRomanRightParen,
                    ] {
                        ui.selectable_value(&mut list_style, value, value.label());
                    }
                    ui.separator();
                    ui.label("字母符号");
                    for value in [
                        ListStyle::UpperLetterDot,
                        ListStyle::UpperLetterParen,
                        ListStyle::UpperLetterRightParen,
                        ListStyle::LowerLetterDot,
                        ListStyle::LowerLetterParen,
                        ListStyle::LowerLetterRightParen,
                    ] {
                        ui.selectable_value(&mut list_style, value, value.label());
                    }
                },
            );
            mini_font_color_button(
                ui,
                &mut self.icon_cache,
                "typo_color",
                color,
                egui::vec2(32.0, 24.0),
                menu_fg,
                |ui| font_color_picker(ui, &mut color, &mut self.recent_colors),
            );
            mini_split_icon_menu_button(
                ui,
                &mut self.icon_cache,
                "typo_warp",
                "arch:text-spacing",
                "文本方向",
                egui::vec2(32.0, 24.0),
                menu_fg,
                TYPO_FAMILY_BG,
                TYPO_ALIGN_ACTIVE,
                |ui| {
                    ui.set_width(220.0);
                    for value in TextWarp::all() {
                        ui.selectable_value(&mut warp, value, value.label());
                    }
                },
            );
        });

        if family != family_before {
            self.apply_text_style(|s| s.font_family = Some(family));
        }
        if font_size != size_before {
            self.apply_text_style(|s| s.font_size = Some(font_size));
        }
        if size_delta != 0 {
            let next = (font_size + size_delta as f32).clamp(8.0, 72.0);
            self.apply_text_style(|s| s.font_size = Some(next));
        }
        if color != color_before {
            self.apply_text_style(|s| s.text_color = Some(color));
        }
        if bold != bold_before {
            self.apply_text_style(|s| s.bold = Some(bold));
        }
        if italic != italic_before {
            self.apply_text_style(|s| s.italic = Some(italic));
        }
        if underline != underline_before {
            self.apply_text_style(|s| s.underline = Some(underline));
        }
        if strike != strike_before {
            self.apply_text_style(|s| s.strikethrough = Some(strike));
        }
        if sup != sup_before {
            self.apply_text_style(|s| s.superscript = Some(sup));
        }
        if sub != sub_before {
            self.apply_text_style(|s| s.subscript = Some(sub));
        }
        if line_height != line_before {
            self.apply_text_style(|s| s.line_height = Some(line_height));
        }
        if letter_spacing != spacing_before {
            self.apply_text_style(|s| s.letter_spacing = Some(letter_spacing));
        }
        if list_style != list_before {
            self.apply_text_style(|s| s.list_style = Some(list_style));
        }
        if warp != warp_before {
            self.apply_text_style(|s| s.text_warp = Some(warp));
        }
        if align != align_before {
            match align {
                0 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Left)),
                1 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Center)),
                2 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Right)),
                3 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Top)),
                4 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Center)),
                _ => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Bottom)),
            }
        }
    }

    /// 开始页的文本样式条：字体、字号、粗斜下划线、颜色、方向、对齐、行高。
    #[allow(dead_code)]
    fn draw_text_style_controls(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        use markd_ui_architecture::{ListStyle, TextAlignH, TextAlignV, TextDirection, TextWarp};

        let first = self
            .selected_style_nodes()
            .first()
            .and_then(|id| self.graph.node(*id))
            .cloned();
        let fonts = [
            "思源黑体",
            "思源宋体",
            "思源等宽",
            "阿里普惠体",
            "阿里普惠体3",
            "鸿蒙黑体",
            "MiSans",
            "OPPO Sans",
            "霞鹜文楷",
            "站酷快乐体",
            "站酷高端黑",
            "得意黑",
            "庞门正道标题体",
            "HarmonyOS Sans",
            "钉钉进步体",
            "抖音美好体",
            "未来荧黑",
            "优设标题黑",
            "优设标题圆",
            "站酷文艺体",
            "站酷庆科黄油体",
            "站酷小薇LOGO体",
            "仓耳渔阳体",
            "荆南麦圆体",
            "阿里妈妈东方大楷",
            "霞鹜臻楷",
            "更纱黑体",
            "一点明体",
            "汇文明朝体",
            "朱雀仿宋",
            "等宽字体",
            "衬线字体",
        ];
        let accent = style.selection;

        let mut family = first
            .as_ref()
            .and_then(|n| n.style.font_family.clone())
            .unwrap_or_else(|| "思源黑体".to_string());
        let family_before = family.clone();

        let mut font_size = first
            .as_ref()
            .and_then(|n| n.style.font_size)
            .unwrap_or(style.font_size);
        let size_before = font_size;

        let mut color = first
            .as_ref()
            .and_then(|n| n.style.text_color)
            .unwrap_or(style.text);
        let color_before = color;

        let mut direction = first
            .as_ref()
            .and_then(|n| n.style.text_direction)
            .unwrap_or(TextDirection::Horizontal);
        let direction_before = direction;

        let align_labels = [
            TextAlignH::Left.label(),
            TextAlignH::Center.label(),
            TextAlignH::Right.label(),
            TextAlignV::Top.label(),
            TextAlignV::Center.label(),
            TextAlignV::Bottom.label(),
        ];
        let current_align = first.as_ref().and_then(|n| {
            n.style
                .h_align
                .map(TextAlignH::label)
                .or_else(|| n.style.v_align.map(TextAlignV::label))
        });
        let mut align = 0usize;
        if let Some(current) = current_align {
            if let Some(i) = align_labels.iter().position(|v| *v == current) {
                align = i;
            }
        }
        let align_before = align;

        let mut line_height = first
            .as_ref()
            .and_then(|n| n.style.line_height)
            .unwrap_or(1.25);
        let line_before = line_height;
        let mut letter_spacing = first
            .as_ref()
            .and_then(|n| n.style.letter_spacing)
            .unwrap_or(0.0);
        let spacing_before = letter_spacing;
        let mut list_style = first
            .as_ref()
            .and_then(|n| n.style.list_style)
            .unwrap_or(ListStyle::None);
        let list_before = list_style;
        let mut warp = first
            .as_ref()
            .and_then(|n| n.style.text_warp)
            .unwrap_or(TextWarp::None);
        let warp_before = warp;

        let bold = first.as_ref().and_then(|n| n.style.bold).unwrap_or(false);
        let italic = first.as_ref().and_then(|n| n.style.italic).unwrap_or(false);
        let underline = first
            .as_ref()
            .and_then(|n| n.style.underline)
            .unwrap_or(false);
        let strikethrough = first
            .as_ref()
            .and_then(|n| n.style.strikethrough)
            .unwrap_or(false);
        let superscript = first
            .as_ref()
            .and_then(|n| n.style.superscript)
            .unwrap_or(false);
        let subscript = first
            .as_ref()
            .and_then(|n| n.style.subscript)
            .unwrap_or(false);

        ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);

        style_menu_button(
            ui,
            TextStyleIcon::Font,
            short_font_label(&family),
            false,
            accent,
            "arch_font_family",
            |ui| {
                for name in fonts {
                    ui.selectable_value(&mut family, name.to_string(), name);
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Size,
            &format!("{}", font_size.round() as i32),
            false,
            accent,
            "arch_font_size",
            |ui| {
                for size in [13.0_f32, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0] {
                    ui.selectable_value(&mut font_size, size, format!("{}px", size as i32));
                }
            },
        );
        if style_toggle_button(ui, TextStyleIcon::Bold, "加粗", bold, accent).clicked() {
            self.apply_text_style(|s| s.bold = Some(!bold));
        }
        if style_toggle_button(ui, TextStyleIcon::Italic, "斜体", italic, accent).clicked() {
            self.apply_text_style(|s| s.italic = Some(!italic));
        }
        if style_toggle_button(ui, TextStyleIcon::Underline, "下划线", underline, accent).clicked()
        {
            self.apply_text_style(|s| s.underline = Some(!underline));
        }
        if style_toggle_button(
            ui,
            TextStyleIcon::Strikethrough,
            "删除线",
            strikethrough,
            accent,
        )
        .clicked()
        {
            self.apply_text_style(|s| s.strikethrough = Some(!strikethrough));
        }
        if style_toggle_button(ui, TextStyleIcon::Superscript, "上标", superscript, accent)
            .clicked()
        {
            self.apply_text_style(|s| s.superscript = Some(!superscript));
        }
        if style_toggle_button(ui, TextStyleIcon::Subscript, "下标", subscript, accent).clicked()
        {
            self.apply_text_style(|s| s.subscript = Some(!subscript));
        }
        style_menu_button(
            ui,
            TextStyleIcon::Color,
            "颜色",
            false,
            color,
            "arch_text_color",
            |ui| {
                ui.color_edit_button_srgba(&mut color);
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Direction,
            match direction {
                TextDirection::Horizontal => "横向",
                TextDirection::VerticalLtr => "竖→",
                TextDirection::VerticalRtl => "竖←",
            },
            false,
            accent,
            "arch_text_direction",
            |ui| {
                for value in TextDirection::all() {
                    ui.selectable_value(&mut direction, value, value.label());
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Align,
            match align {
                0 => "左",
                1 => "居中",
                2 => "右",
                3 => "顶",
                4 => "垂中",
                _ => "底",
            },
            false,
            accent,
            "arch_text_align",
            |ui| {
                for (i, label) in align_labels.iter().enumerate() {
                    ui.selectable_value(&mut align, i, *label);
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::LineHeight,
            "间距",
            false,
            accent,
            "arch_spacing",
            |ui| {
                ui.set_width(260.0);
                ui.label("行间距");
                let mut percent = line_height * 100.0;
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut percent, 80.0..=300.0).suffix("%"));
                    ui.add(egui::DragValue::new(&mut percent).speed(1.0).suffix("%"));
                });
                line_height = (percent / 100.0).clamp(0.8, 3.0);
                ui.separator();
                ui.label("字间距");
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut letter_spacing, -5.0..=20.0).suffix("px"));
                    ui.add(
                        egui::DragValue::new(&mut letter_spacing)
                            .speed(0.1)
                            .suffix("px"),
                    );
                });
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::Warp,
            "旋转",
            false,
            accent,
            "arch_text_warp",
            |ui| {
                for value in TextWarp::all() {
                    ui.selectable_value(&mut warp, value, value.label());
                }
            },
        );
        style_menu_button(
            ui,
            TextStyleIcon::List,
            "引用",
            false,
            accent,
            "arch_list_style",
            |ui| {
                ui.set_width(260.0);
                ui.label("形状符号");
                for value in [
                    ListStyle::None,
                    ListStyle::Bullet,
                    ListStyle::CircleBullet,
                    ListStyle::SquareBullet,
                ] {
                    ui.selectable_value(&mut list_style, value, value.label());
                }
                ui.separator();
                ui.label("数字符号");
                for value in [
                    ListStyle::DecimalDot,
                    ListStyle::DecimalParen,
                    ListStyle::DecimalRightParen,
                    ListStyle::UpperRomanDot,
                    ListStyle::UpperRomanParen,
                    ListStyle::UpperRomanRightParen,
                    ListStyle::LowerRomanDot,
                    ListStyle::LowerRomanParen,
                    ListStyle::LowerRomanRightParen,
                ] {
                    ui.selectable_value(&mut list_style, value, value.label());
                }
                ui.separator();
                ui.label("字母符号");
                for value in [
                    ListStyle::UpperLetterDot,
                    ListStyle::UpperLetterParen,
                    ListStyle::UpperLetterRightParen,
                    ListStyle::LowerLetterDot,
                    ListStyle::LowerLetterParen,
                    ListStyle::LowerLetterRightParen,
                ] {
                    ui.selectable_value(&mut list_style, value, value.label());
                }
            },
        );
        if family != family_before {
            self.apply_text_style(|s| s.font_family = Some(family));
        }
        if font_size != size_before {
            self.apply_text_style(|s| s.font_size = Some(font_size));
        }
        if color != color_before {
            self.apply_text_style(|s| s.text_color = Some(color));
        }
        if direction != direction_before {
            self.apply_text_style(|s| s.text_direction = Some(direction));
        }
        if align != align_before {
            match align {
                0 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Left)),
                1 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Center)),
                2 => self.apply_text_style(|s| s.h_align = Some(TextAlignH::Right)),
                3 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Top)),
                4 => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Center)),
                _ => self.apply_text_style(|s| s.v_align = Some(TextAlignV::Bottom)),
            }
        }
        if line_height != line_before {
            self.apply_text_style(|s| s.line_height = Some(line_height));
        }
        if letter_spacing != spacing_before {
            self.apply_text_style(|s| s.letter_spacing = Some(letter_spacing));
        }
        if list_style != list_before {
            self.apply_text_style(|s| s.list_style = Some(list_style));
        }
        if warp != warp_before {
            self.apply_text_style(|s| s.text_warp = Some(warp));
        }
    }

    /// 跨整个窗口的底部状态栏：统计、视图导航、缩放。
    fn draw_status_bar(&mut self, ui: &mut egui::Ui) {
        let word_count: usize = self
            .graph
            .nodes()
            .map(|(_, node)| node.text.chars().count())
            .sum::<usize>()
            + self
                .graph
                .edges()
                .iter()
                .map(|edge| edge.label.chars().count())
                .sum::<usize>();
        let shape_count = self.graph.node_count();
        // 工作区 horizontal 之后 available_width 可能比 clip_rect 宽几十像素，
        // 右对齐控件会被窗口裁掉；状态栏必须严格贴着 clip_rect。
        let clip = ui.clip_rect();
        let status_rect = egui::Rect::from_min_size(
            egui::pos2(clip.left(), clip.bottom() - ARCH_STATUS_H),
            egui::vec2(clip.width(), ARCH_STATUS_H),
        );
        let mut status_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(status_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        {
            status_ui.label(format!("字数：{word_count}"));
            status_ui.label(format!("图形数：{shape_count}"));
            status_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("复位").clicked() {
                    self.canvas.reset_view();
                }
                ui.label(format!("{}%", (self.canvas.zoom * 100.0) as u32));
                if ui.button("+").clicked() {
                    self.canvas.zoom_by(1.15);
                }
                let mut zoom = self.canvas.zoom;
                let slider = ui.add_sized(
                    egui::vec2(140.0, 16.0),
                    egui::Slider::new(&mut zoom, 0.25..=2.5).show_value(false),
                );
                if slider.changed() {
                    self.canvas.zoom_by(zoom / self.canvas.zoom);
                }
                if ui.button("−").clicked() {
                    self.canvas.zoom_by(1.0 / 1.15);
                }
                if view_nav_button(ui, self.canvas.minimap_open) {
                    self.canvas.minimap_open = !self.canvas.minimap_open;
                }
            });
        }
    }
}

fn shape_library(style: &markd_ui_architecture::ArchitectureStyle) -> Vec<ShapeCategory> {
    use markd_ui_architecture::NodeShape as S;
    let c = |r, g, b| egui::Color32::from_rgb(r, g, b);
    let p = |label, text, icon, shape, accent, size| {
        preset(style, label, text, icon, shape, accent, size)
    };
    let basic = vec![
        p(
            "文本",
            "文本",
            ShapeIcon::Text,
            S::Text,
            c(100, 116, 139),
            egui::vec2(130.0, 48.0),
        ),
        p(
            "便签",
            "便签",
            ShapeIcon::Note,
            S::Note,
            c(234, 179, 8),
            egui::vec2(160.0, 96.0),
        ),
        p(
            "圆角",
            "圆角框",
            ShapeIcon::Rounded,
            S::Rounded,
            c(96, 165, 250),
            egui::vec2(160.0, 60.0),
        ),
        p(
            "椭圆",
            "椭圆",
            ShapeIcon::Ellipse,
            S::Ellipse,
            c(20, 184, 166),
            egui::vec2(140.0, 64.0),
        ),
        p(
            "矩形",
            "矩形",
            ShapeIcon::Rect,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "正方形",
            "正方形",
            ShapeIcon::Square,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(120.0, 96.0),
        ),
        p(
            "三角形",
            "三角形",
            ShapeIcon::Triangle,
            S::Triangle,
            c(245, 158, 11),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "直角三角形",
            "直角三角形",
            ShapeIcon::RightTriangle,
            S::RightTriangle,
            c(245, 158, 11),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "菱形",
            "菱形",
            ShapeIcon::Diamond,
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "五边形",
            "五边形",
            ShapeIcon::Pentagon,
            S::Pentagon,
            c(139, 92, 246),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "六边形",
            "六边形",
            ShapeIcon::Hexagon,
            S::Hexagon,
            c(16, 185, 129),
            egui::vec2(140.0, 80.0),
        ),
        p(
            "八边形",
            "八边形",
            ShapeIcon::Octagon,
            S::Octagon,
            c(239, 68, 68),
            egui::vec2(140.0, 80.0),
        ),
        p(
            "星形",
            "星形",
            ShapeIcon::Star,
            S::Star,
            c(234, 179, 8),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "云形",
            "云形",
            ShapeIcon::Cloud,
            S::Cloud,
            c(14, 165, 233),
            egui::vec2(160.0, 80.0),
        ),
        p(
            "柱形",
            "柱形",
            ShapeIcon::Cylinder,
            S::Cylinder,
            c(100, 116, 139),
            egui::vec2(140.0, 84.0),
        ),
        p(
            "数据库",
            "数据库",
            ShapeIcon::Database,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(140.0, 84.0),
        ),
        p(
            "括号",
            "代码块",
            ShapeIcon::Braces,
            S::Rounded,
            c(139, 92, 246),
            egui::vec2(150.0, 64.0),
        ),
        p(
            "代码",
            "代码",
            ShapeIcon::Code,
            S::Rect,
            c(37, 99, 235),
            egui::vec2(170.0, 64.0),
        ),
    ];
    let flow = vec![
        p(
            "起止",
            "开始/结束",
            ShapeIcon::Rounded,
            S::Rounded,
            c(34, 163, 92),
            egui::vec2(150.0, 56.0),
        ),
        p(
            "处理",
            "处理步骤",
            ShapeIcon::Rect,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "判断",
            "条件判断",
            ShapeIcon::Diamond,
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(150.0, 90.0),
        ),
        p(
            "子流程",
            "子流程",
            ShapeIcon::Plus,
            S::Rect,
            c(139, 92, 246),
            egui::vec2(176.0, 68.0),
        ),
        p(
            "数据",
            "数据",
            ShapeIcon::Database,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(150.0, 64.0),
        ),
    ];
    let uml = vec![
        p(
            "类",
            "类名",
            ShapeIcon::Rect,
            S::Rect,
            c(37, 99, 235),
            egui::vec2(180.0, 78.0),
        ),
        p(
            "接口",
            "interface",
            ShapeIcon::Rounded,
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "组件",
            "组件",
            ShapeIcon::Plus,
            S::Rect,
            c(124, 58, 237),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "用例",
            "用例",
            ShapeIcon::Ellipse,
            S::Ellipse,
            c(20, 184, 166),
            egui::vec2(150.0, 70.0),
        ),
    ];
    let er = vec![
        p(
            "实体",
            "实体",
            ShapeIcon::Rect,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(160.0, 64.0),
        ),
        p(
            "关系",
            "关系",
            ShapeIcon::Diamond,
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(140.0, 88.0),
        ),
        p(
            "属性",
            "属性",
            ShapeIcon::Ellipse,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(140.0, 62.0),
        ),
    ];
    let network = vec![
        p(
            "客户端",
            "客户端",
            ShapeIcon::Rounded,
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "服务器",
            "服务器",
            ShapeIcon::Rect,
            S::Rect,
            c(100, 116, 139),
            egui::vec2(160.0, 64.0),
        ),
        p(
            "路由器",
            "路由器",
            ShapeIcon::Diamond,
            S::Diamond,
            c(245, 158, 11),
            egui::vec2(140.0, 88.0),
        ),
        p(
            "防火墙",
            "防火墙",
            ShapeIcon::Rect,
            S::Rect,
            c(239, 68, 68),
            egui::vec2(160.0, 60.0),
        ),
    ];
    let cloud = vec![
        p(
            "AWS",
            "AWS 云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(255, 153, 0),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "Azure",
            "Azure 云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(0, 120, 212),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "GCP",
            "GCP 云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(66, 133, 244),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "阿里云",
            "阿里云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(255, 108, 0),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "对象存储",
            "对象存储",
            ShapeIcon::Database,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(150.0, 62.0),
        ),
        p(
            "函数计算",
            "函数计算",
            ShapeIcon::Code,
            S::Diamond,
            c(139, 92, 246),
            egui::vec2(140.0, 88.0),
        ),
    ];
    let pyramid = vec![
        p(
            "分层",
            "金字塔",
            ShapeIcon::Pyramid1,
            S::Pyramid,
            c(239, 68, 68),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "倒锥",
            "倒金字塔",
            ShapeIcon::Pyramid2,
            S::Pyramid,
            c(59, 130, 246),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "层叠",
            "层叠金字塔",
            ShapeIcon::Pyramid3,
            S::Pyramid,
            c(37, 99, 235),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "暖色",
            "暖色金字塔",
            ShapeIcon::Pyramid4,
            S::Pyramid,
            c(249, 115, 22),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "青绿",
            "青绿金字塔",
            ShapeIcon::Pyramid5,
            S::Pyramid,
            c(16, 185, 129),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "多彩",
            "多彩金字塔",
            ShapeIcon::Pyramid6,
            S::Pyramid,
            c(217, 70, 239),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "渐变",
            "渐变金字塔",
            ShapeIcon::Pyramid7,
            S::Pyramid,
            c(14, 165, 233),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "深蓝",
            "深蓝金字塔",
            ShapeIcon::Pyramid8,
            S::Pyramid,
            c(30, 64, 175),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "阶梯",
            "阶梯金字塔",
            ShapeIcon::Pyramid9,
            S::Pyramid,
            c(139, 92, 246),
            egui::vec2(150.0, 96.0),
        ),
    ];
    let bpmn = vec![
        p(
            "文档",
            "业务文档",
            ShapeIcon::BpmnDocument,
            S::Document,
            c(100, 116, 139),
            egui::vec2(150.0, 82.0),
        ),
        p(
            "括号",
            "括号边界",
            ShapeIcon::BpmnBracket,
            S::Bracket,
            c(71, 85, 105),
            egui::vec2(160.0, 72.0),
        ),
        p(
            "虚线框",
            "待定节点",
            ShapeIcon::BpmnDashed,
            S::Dashed,
            c(148, 163, 184),
            egui::vec2(160.0, 64.0),
        ),
        p(
            "数据",
            "业务数据",
            ShapeIcon::BpmnCylinder,
            S::Cylinder,
            c(5, 150, 105),
            egui::vec2(140.0, 84.0),
        ),
        p(
            "任务",
            "业务任务",
            ShapeIcon::BpmnHexagon,
            S::Hexagon,
            c(37, 99, 235),
            egui::vec2(150.0, 80.0),
        ),
        p(
            "消息",
            "消息事件",
            ShapeIcon::BpmnEnvelope,
            S::Envelope,
            c(14, 165, 233),
            egui::vec2(150.0, 78.0),
        ),
        p(
            "标记文档",
            "标记文档",
            ShapeIcon::BpmnDocumentMark,
            S::DocumentMark,
            c(234, 179, 8),
            egui::vec2(150.0, 82.0),
        ),
        p(
            "配置文档",
            "配置文档",
            ShapeIcon::BpmnDocumentGear,
            S::DocumentGear,
            c(124, 58, 237),
            egui::vec2(150.0, 82.0),
        ),
        p(
            "安全任务",
            "安全任务",
            ShapeIcon::BpmnHexagonLock,
            S::HexagonLock,
            c(239, 68, 68),
            egui::vec2(150.0, 80.0),
        ),
    ];
    let class_diagram = vec![
        p(
            "类",
            "类名",
            ShapeIcon::UmlClass,
            S::Class,
            c(37, 99, 235),
            egui::vec2(170.0, 96.0),
        ),
        p(
            "接口",
            "接口名",
            ShapeIcon::UmlInterface,
            S::Interface,
            c(14, 165, 233),
            egui::vec2(170.0, 96.0),
        ),
        p(
            "枚举",
            "枚举名",
            ShapeIcon::UmlEnum,
            S::Enum,
            c(139, 92, 246),
            egui::vec2(170.0, 96.0),
        ),
        p(
            "包",
            "包名",
            ShapeIcon::UmlPackage,
            S::Package,
            c(5, 150, 105),
            egui::vec2(170.0, 90.0),
        ),
    ];
    let sequence = vec![
        p(
            "参与者",
            "参与者",
            ShapeIcon::SeqActor,
            S::Actor,
            c(100, 116, 139),
            egui::vec2(110.0, 100.0),
        ),
        p(
            "生命线",
            "生命线",
            ShapeIcon::SeqLifeline,
            S::Lifeline,
            c(71, 85, 105),
            egui::vec2(110.0, 110.0),
        ),
        p(
            "对象",
            "对象",
            ShapeIcon::SeqParticipant,
            S::Participant,
            c(37, 99, 235),
            egui::vec2(150.0, 70.0),
        ),
        p(
            "消息",
            "消息",
            ShapeIcon::SeqMessage,
            S::Message,
            c(14, 165, 233),
            egui::vec2(170.0, 52.0),
        ),
    ];
    let swimlane = vec![
        p(
            "泳道",
            "泳道",
            ShapeIcon::Lane,
            S::Lane,
            c(59, 130, 246),
            egui::vec2(220.0, 86.0),
        ),
        p(
            "池",
            "池",
            ShapeIcon::Pool,
            S::Pool,
            c(100, 116, 139),
            egui::vec2(240.0, 92.0),
        ),
        p(
            "阶段",
            "阶段",
            ShapeIcon::Phase,
            S::Phase,
            c(16, 185, 129),
            egui::vec2(190.0, 74.0),
        ),
        p(
            "网关",
            "网关",
            ShapeIcon::Gate,
            S::Gate,
            c(217, 119, 6),
            egui::vec2(130.0, 86.0),
        ),
    ];
    vec![
        ShapeCategory {
            name: "基础图形",
            items: basic,
        },
        ShapeCategory {
            name: "Flowchart 流程图",
            items: flow,
        },
        ShapeCategory {
            name: "UML",
            items: uml,
        },
        ShapeCategory {
            name: "ER 图",
            items: er,
        },
        ShapeCategory {
            name: "网络拓扑",
            items: network,
        },
        ShapeCategory {
            name: "云厂商 / 云服务",
            items: cloud,
        },
        ShapeCategory {
            name: "金字塔",
            items: pyramid,
        },
        ShapeCategory {
            name: "BPMN",
            items: bpmn,
        },
        ShapeCategory {
            name: "UML 类图",
            items: class_diagram,
        },
        ShapeCategory {
            name: "UML 时序",
            items: sequence,
        },
        ShapeCategory {
            name: "泳道 / 流程",
            items: swimlane,
        },
    ]
}

fn draw_shape_icon(ui: &mut egui::Ui, rect: egui::Rect, icon: ShapeIcon, color: egui::Color32) {
    let painter = ui.painter();
    let r = rect.shrink(4.0);
    let stroke = egui::Stroke::new(1.4, color);
    let fill = egui::Color32::TRANSPARENT;
    let line = |a, b| painter.line_segment([a, b], stroke);
    let c = r.center();
    match icon {
        ShapeIcon::Text => {
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(15.0),
                color,
            );
        }
        ShapeIcon::Note => {
            painter.rect_stroke(r, 2.0, stroke, egui::StrokeKind::Inside);
            let fold = egui::pos2(r.right() - 7.0, r.top());
            line(fold, egui::pos2(fold.x, fold.y + 7.0));
            line(fold, egui::pos2(fold.x + 7.0, fold.y));
        }
        ShapeIcon::Rounded => {
            painter.rect_stroke(r, 9.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeIcon::Ellipse => {
            painter.add(egui::Shape::ellipse_stroke(c, r.size() * 0.5, stroke));
        }
        ShapeIcon::Rect | ShapeIcon::Cylinder | ShapeIcon::Braces | ShapeIcon::Code => {
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            if icon == ShapeIcon::Braces {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "{ }",
                    egui::FontId::proportional(12.0),
                    color,
                );
            } else if icon == ShapeIcon::Code {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "</>",
                    egui::FontId::proportional(10.0),
                    color,
                );
            } else if icon == ShapeIcon::Cylinder {
                line(
                    egui::pos2(r.left(), r.top() + 6.0),
                    egui::pos2(r.right(), r.top() + 6.0),
                );
                line(
                    egui::pos2(r.left(), r.bottom() - 6.0),
                    egui::pos2(r.right(), r.bottom() - 6.0),
                );
            }
        }
        ShapeIcon::Square => {
            let side = r.height().min(r.width());
            let sq = egui::Rect::from_center_size(c, egui::vec2(side, side));
            painter.rect_stroke(sq, 1.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeIcon::Triangle
        | ShapeIcon::RightTriangle
        | ShapeIcon::Diamond
        | ShapeIcon::Pentagon
        | ShapeIcon::Hexagon
        | ShapeIcon::Octagon
        | ShapeIcon::Star => {
            let pts = match icon {
                ShapeIcon::Triangle => vec![
                    egui::pos2(c.x, r.top()),
                    egui::pos2(r.right(), r.bottom()),
                    egui::pos2(r.left(), r.bottom()),
                ],
                ShapeIcon::RightTriangle => vec![
                    egui::pos2(r.left(), r.top()),
                    egui::pos2(r.right(), r.top()),
                    egui::pos2(r.left(), r.bottom()),
                ],
                ShapeIcon::Diamond => vec![
                    egui::pos2(c.x, r.top()),
                    egui::pos2(r.right(), c.y),
                    egui::pos2(c.x, r.bottom()),
                    egui::pos2(r.left(), c.y),
                ],
                ShapeIcon::Pentagon => regular_polygon(c, r.size() * 0.48, 5, -90.0),
                ShapeIcon::Hexagon => regular_polygon(c, r.size() * 0.48, 6, 0.0),
                ShapeIcon::Octagon => regular_polygon(c, r.size() * 0.48, 8, 22.5),
                ShapeIcon::Star => star_polygon(c, r.size() * 0.48, 5),
                _ => Vec::new(),
            };
            if icon == ShapeIcon::Star {
                for (i, p) in pts.iter().enumerate() {
                    line(*p, pts[(i + 1) % pts.len()]);
                }
            } else {
                painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
            }
        }
        ShapeIcon::Cloud => {
            let mut poly = regular_polygon(c + egui::vec2(0.0, 2.0), r.size() * 0.42, 8, 0.0);
            poly.push(egui::pos2(r.left() + 3.0, r.bottom() - 3.0));
            poly.push(egui::pos2(r.right() - 3.0, r.bottom() - 3.0));
            painter.add(egui::Shape::convex_polygon(poly, fill, stroke));
        }
        ShapeIcon::Database => {
            let top = egui::Rect::from_min_size(
                egui::pos2(r.left(), r.top()),
                egui::vec2(r.width(), 9.0),
            );
            let bottom = egui::Rect::from_min_size(
                egui::pos2(r.left(), r.bottom() - 9.0),
                egui::vec2(r.width(), 9.0),
            );
            painter.add(egui::Shape::ellipse_stroke(
                top.center(),
                top.size() * 0.5,
                stroke,
            ));
            painter.add(egui::Shape::ellipse_stroke(
                bottom.center(),
                bottom.size() * 0.5,
                stroke,
            ));
            line(
                egui::pos2(r.left(), top.center().y),
                egui::pos2(r.left(), bottom.center().y),
            );
            line(
                egui::pos2(r.right(), top.center().y),
                egui::pos2(r.right(), bottom.center().y),
            );
        }
        ShapeIcon::Plus => {
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            line(
                egui::pos2(c.x, r.top() + 5.0),
                egui::pos2(c.x, r.bottom() - 5.0),
            );
            line(
                egui::pos2(r.left() + 5.0, c.y),
                egui::pos2(r.right() - 5.0, c.y),
            );
        }
        ShapeIcon::Pyramid1
        | ShapeIcon::Pyramid2
        | ShapeIcon::Pyramid3
        | ShapeIcon::Pyramid4
        | ShapeIcon::Pyramid5
        | ShapeIcon::Pyramid6
        | ShapeIcon::Pyramid7
        | ShapeIcon::Pyramid8
        | ShapeIcon::Pyramid9 => {
            let index = match icon {
                ShapeIcon::Pyramid1 => 0,
                ShapeIcon::Pyramid2 => 1,
                ShapeIcon::Pyramid3 => 2,
                ShapeIcon::Pyramid4 => 3,
                ShapeIcon::Pyramid5 => 4,
                ShapeIcon::Pyramid6 => 5,
                ShapeIcon::Pyramid7 => 6,
                ShapeIcon::Pyramid8 => 7,
                _ => 8,
            };
            draw_pyramid_icon(painter, r, index, color);
        }
        ShapeIcon::BpmnDocument
        | ShapeIcon::BpmnBracket
        | ShapeIcon::BpmnDashed
        | ShapeIcon::BpmnCylinder
        | ShapeIcon::BpmnHexagon
        | ShapeIcon::BpmnEnvelope
        | ShapeIcon::BpmnDocumentMark
        | ShapeIcon::BpmnDocumentGear
        | ShapeIcon::BpmnHexagonLock => draw_bpmn_icon(painter, r, icon, color),
        ShapeIcon::UmlClass
        | ShapeIcon::UmlInterface
        | ShapeIcon::UmlEnum
        | ShapeIcon::UmlPackage
        | ShapeIcon::SeqActor
        | ShapeIcon::SeqLifeline
        | ShapeIcon::SeqParticipant
        | ShapeIcon::SeqMessage
        | ShapeIcon::Lane
        | ShapeIcon::Pool
        | ShapeIcon::Phase
        | ShapeIcon::Gate => draw_structure_icon(painter, r, icon, color),
    }
}

fn draw_pyramid_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    index: usize,
    stroke_color: egui::Color32,
) {
    use egui::Color32;
    let palettes: [[Color32; 3]; 9] = [
        [
            Color32::from_rgb(251, 191, 36),
            Color32::from_rgb(239, 68, 68),
            Color32::from_rgb(37, 99, 235),
        ],
        [
            Color32::from_rgb(239, 68, 68),
            Color32::from_rgb(244, 114, 182),
            Color32::from_rgb(59, 130, 246),
        ],
        [
            Color32::from_rgb(125, 211, 252),
            Color32::from_rgb(96, 165, 250),
            Color32::from_rgb(37, 99, 235),
        ],
        [
            Color32::from_rgb(253, 224, 71),
            Color32::from_rgb(249, 115, 22),
            Color32::from_rgb(239, 68, 68),
        ],
        [
            Color32::from_rgb(167, 243, 208),
            Color32::from_rgb(52, 211, 153),
            Color32::from_rgb(16, 185, 129),
        ],
        [
            Color32::from_rgb(251, 146, 60),
            Color32::from_rgb(217, 70, 239),
            Color32::from_rgb(59, 130, 246),
        ],
        [
            Color32::from_rgb(74, 222, 128),
            Color32::from_rgb(14, 165, 233),
            Color32::from_rgb(124, 58, 237),
        ],
        [
            Color32::from_rgb(30, 64, 175),
            Color32::from_rgb(37, 99, 235),
            Color32::from_rgb(96, 165, 250),
        ],
        [
            Color32::from_rgb(52, 211, 153),
            Color32::from_rgb(14, 165, 233),
            Color32::from_rgb(139, 92, 246),
        ],
    ];
    let bands = markd_ui_architecture::pyramid_bands(rect);
    for (band, color) in bands.iter().zip(palettes[index]) {
        painter.add(egui::Shape::convex_polygon(
            band.clone(),
            color,
            egui::Stroke::NONE,
        ));
    }
    let mut outline = bands[2].clone();
    outline.insert(0, bands[0][0]);
    painter.add(egui::Shape::line(
        outline,
        egui::Stroke::new(1.0, stroke_color),
    ));
    if matches!(index, 2 | 5 | 6 | 8) {
        painter.line_segment(
            [
                egui::pos2(rect.left() - 1.0, rect.bottom() + 2.0),
                egui::pos2(rect.right() + 1.0, rect.bottom() + 2.0),
            ],
            egui::Stroke::new(1.0, stroke_color),
        );
    }
}

fn draw_bpmn_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: ShapeIcon,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.4, color);
    let c = rect.center();
    let line = |a, b| painter.line_segment([a, b], stroke);
    match icon {
        ShapeIcon::BpmnDocument | ShapeIcon::BpmnDocumentMark | ShapeIcon::BpmnDocumentGear => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let fold = egui::pos2(rect.right() - 7.0, rect.top());
            line(fold, egui::pos2(fold.x, fold.y + 7.0));
            line(fold, egui::pos2(fold.x + 7.0, fold.y));
            if icon == ShapeIcon::BpmnDocumentMark {
                painter.circle_filled(c + egui::vec2(0.0, 6.0), 2.5, color);
            } else if icon == ShapeIcon::BpmnDocumentGear {
                painter.circle_stroke(c + egui::vec2(0.0, 5.0), 3.5, stroke);
                line(c + egui::vec2(-5.0, 5.0), c + egui::vec2(5.0, 5.0));
                line(c + egui::vec2(0.0, 0.0), c + egui::vec2(0.0, 10.0));
            }
        }
        ShapeIcon::BpmnBracket => {
            line(egui::pos2(rect.left() + 6.0, rect.top()), rect.left_top());
            line(
                rect.left_top(),
                egui::pos2(rect.left() + 6.0, rect.bottom()),
            );
            line(egui::pos2(rect.right() - 6.0, rect.top()), rect.right_top());
            line(
                rect.right_top(),
                egui::pos2(rect.right() - 6.0, rect.bottom()),
            );
        }
        ShapeIcon::BpmnDashed => {
            for (a, b) in [
                (rect.left_top(), rect.right_top()),
                (rect.right_top(), rect.right_bottom()),
                (rect.right_bottom(), rect.left_bottom()),
                (rect.left_bottom(), rect.left_top()),
            ] {
                let len = (b - a).length();
                let dir = (b - a) / len.max(1e-6);
                let mut at = 0.0;
                while at < len {
                    line(a + dir * at, a + dir * (at + 5.0).min(len));
                    at += 8.0;
                }
            }
        }
        ShapeIcon::BpmnCylinder => {
            let top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 8.0));
            let bottom = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - 8.0),
                egui::vec2(rect.width(), 8.0),
            );
            painter.add(egui::Shape::ellipse_stroke(
                top.center(),
                top.size() * 0.5,
                stroke,
            ));
            painter.add(egui::Shape::ellipse_stroke(
                bottom.center(),
                bottom.size() * 0.5,
                stroke,
            ));
            line(
                egui::pos2(rect.left(), top.center().y),
                egui::pos2(rect.left(), bottom.center().y),
            );
            line(
                egui::pos2(rect.right(), top.center().y),
                egui::pos2(rect.right(), bottom.center().y),
            );
        }
        ShapeIcon::BpmnEnvelope => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            line(rect.left_top(), c);
            line(rect.right_top(), c);
            line(rect.left_bottom(), c);
            line(rect.right_bottom(), c);
        }
        ShapeIcon::BpmnHexagon | ShapeIcon::BpmnHexagonLock => {
            let pts = regular_polygon(c, rect.size() * 0.48, 6, 0.0);
            painter.add(egui::Shape::convex_polygon(
                pts,
                egui::Color32::TRANSPARENT,
                stroke,
            ));
            if icon == ShapeIcon::BpmnHexagonLock {
                painter.rect_stroke(
                    egui::Rect::from_center_size(c + egui::vec2(0.0, 2.0), egui::vec2(9.0, 7.0)),
                    1.5,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                painter.add(egui::Shape::ellipse_stroke(
                    c - egui::vec2(0.0, 3.0),
                    egui::vec2(3.0, 3.0),
                    stroke,
                ));
            }
        }
        _ => {}
    }
}

fn draw_structure_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: ShapeIcon,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.4, color);
    let c = rect.center();
    let line = |a, b| painter.line_segment([a, b], stroke);
    match icon {
        ShapeIcon::UmlClass | ShapeIcon::UmlInterface | ShapeIcon::UmlEnum => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            for y in [
                rect.top() + rect.height() / 3.0,
                rect.top() + rect.height() * 2.0 / 3.0,
            ] {
                line(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y));
            }
            if icon == ShapeIcon::UmlInterface {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "I",
                    egui::FontId::proportional(10.0),
                    color,
                );
            } else if icon == ShapeIcon::UmlEnum {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "E",
                    egui::FontId::proportional(10.0),
                    color,
                );
            }
        }
        ShapeIcon::UmlPackage => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let tab = egui::pos2(rect.left() + 10.0, rect.top());
            line(rect.left_top(), tab);
            line(tab, egui::pos2(tab.x, tab.y + 6.0));
        }
        ShapeIcon::SeqActor => {
            painter.add(egui::Shape::circle_stroke(
                c - egui::vec2(0.0, 9.0),
                4.5,
                stroke,
            ));
            line(c - egui::vec2(0.0, 4.0), c + egui::vec2(0.0, 9.0));
            line(c + egui::vec2(-8.0, 0.0), c + egui::vec2(8.0, 0.0));
            line(c + egui::vec2(0.0, 9.0), c + egui::vec2(-6.0, 15.0));
            line(c + egui::vec2(0.0, 9.0), c + egui::vec2(6.0, 15.0));
        }
        ShapeIcon::SeqLifeline => {
            painter.add(egui::Shape::circle_stroke(
                egui::pos2(c.x, rect.top() + 5.0),
                4.0,
                stroke,
            ));
            let mut y = rect.top() + 12.0;
            while y < rect.bottom() - 2.0 {
                line(
                    egui::pos2(c.x, y),
                    egui::pos2(c.x, (y + 4.0).min(rect.bottom())),
                );
                y += 8.0;
            }
        }
        ShapeIcon::SeqParticipant => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let y = rect.top() + 6.0;
            line(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y));
        }
        ShapeIcon::SeqMessage => {
            let y = c.y;
            line(
                egui::pos2(rect.left() + 3.0, y),
                egui::pos2(rect.right() - 3.0, y),
            );
            let tip = egui::pos2(rect.right() - 3.0, y);
            line(tip, egui::pos2(tip.x - 6.0, tip.y - 4.0));
            line(tip, egui::pos2(tip.x - 6.0, tip.y + 4.0));
        }
        ShapeIcon::Lane => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let x = rect.left() + rect.width() * 0.32;
            let mut y = rect.top() + 3.0;
            while y < rect.bottom() - 2.0 {
                line(
                    egui::pos2(x, y),
                    egui::pos2(x, (y + 5.0).min(rect.bottom())),
                );
                y += 9.0;
            }
        }
        ShapeIcon::Pool => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let x = rect.left() + 11.0;
            line(egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom()));
        }
        ShapeIcon::Phase => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let y = rect.top() + 6.0;
            line(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y));
            line(egui::pos2(c.x, y), egui::pos2(c.x - 4.0, y + 5.0));
            line(egui::pos2(c.x, y), egui::pos2(c.x + 4.0, y + 5.0));
        }
        ShapeIcon::Gate => {
            let r = 10.0;
            let pts = vec![
                egui::pos2(c.x, c.y - r),
                egui::pos2(c.x + r, c.y),
                egui::pos2(c.x, c.y + r),
                egui::pos2(c.x - r, c.y),
            ];
            painter.add(egui::Shape::convex_polygon(
                pts,
                egui::Color32::TRANSPARENT,
                stroke,
            ));
        }
        _ => {}
    }
}

fn regular_polygon(
    center: egui::Pos2,
    radius: egui::Vec2,
    sides: usize,
    offset_deg: f32,
) -> Vec<egui::Pos2> {
    (0..sides)
        .map(|i| {
            let angle = (offset_deg + i as f32 * 360.0 / sides as f32).to_radians();
            egui::pos2(
                center.x + angle.cos() * radius.x,
                center.y + angle.sin() * radius.y,
            )
        })
        .collect()
}

fn star_polygon(center: egui::Pos2, radius: egui::Vec2, points: usize) -> Vec<egui::Pos2> {
    (0..points * 2)
        .map(|i| {
            let angle = (-90.0 + i as f32 * 180.0 / points as f32).to_radians();
            let k = if i % 2 == 0 { 1.0 } else { 0.45 };
            egui::pos2(
                center.x + angle.cos() * radius.x * k,
                center.y + angle.sin() * radius.y * k,
            )
        })
        .collect()
}

impl MarkdApp {
    /// 打开架构图编辑器。与思维导图 / Git 图一致，默认就是可拖出主窗口的独立窗口。
    pub(crate) fn open_architecture_dialog(&mut self) {
        let seq = self.architecture_dialog.open_seq.wrapping_add(1);
        let icon_cache = std::mem::take(&mut self.architecture_dialog.icon_cache);
        let recent_colors = std::mem::take(&mut self.architecture_dialog.recent_colors);
        let format_brush = self.architecture_dialog.format_brush.take();
        self.architecture_dialog = ArchitectureDialog {
            icon_cache,
            recent_colors,
            format_brush,
            open: true,
            detached: true,
            open_seq: seq,
            graph: markd_ui_architecture::ArchitectureGraph::sample(),
            canvas: markd_ui_architecture::ArchitectureCanvas::default(),
            ribbon_tab: 0,
            drawer_open: false,
            target_block: None,
            mermaid_text: markd_ui_architecture::ArchitectureGraph::sample().to_mermaid(),
            drag_preset: None,
            library_open: false,
        };
    }

    /// 编辑文档里已有的 architecture 块：把 @node/@edge 还原成 SlotMap 图。
    pub(crate) fn open_architecture_dialog_for(&mut self, idx: usize) {
        let Some(crate::ast::Block::Diagram { kind, code, .. }) = self.doc.blocks.get(idx) else {
            return;
        };
        if *kind != crate::ast::DiagramKind::Architecture {
            return;
        }
        let code = code.clone();
        let graph = markd_ui_architecture::ArchitectureGraph::from_source(&code);
        let mermaid_text = graph.to_mermaid();
        let seq = self.architecture_dialog.open_seq.wrapping_add(1);
        let icon_cache = std::mem::take(&mut self.architecture_dialog.icon_cache);
        let recent_colors = std::mem::take(&mut self.architecture_dialog.recent_colors);
        let format_brush = self.architecture_dialog.format_brush.take();
        self.architecture_dialog = ArchitectureDialog {
            icon_cache,
            recent_colors,
            format_brush,
            open: true,
            detached: true,
            open_seq: seq,
            graph,
            canvas: markd_ui_architecture::ArchitectureCanvas::default(),
            ribbon_tab: 0,
            drawer_open: false,
            target_block: Some(idx),
            mermaid_text,
            drag_preset: None,
            library_open: false,
        };
    }

    /// 确认：把画布里的节点/边写成 ```architecture 围栏，新建块插入文档，已有块原地替换。
    pub(crate) fn confirm_architecture_dialog(&mut self) {
        let body = self.architecture_dialog.graph.to_source();
        if body.trim().is_empty() {
            self.status = "架构图至少需要一个节点".to_string();
            return;
        }
        let source = format!("```architecture\n{body}\n```");
        if let Some(idx) = self.architecture_dialog.target_block {
            if matches!(
                self.doc.blocks.get(idx),
                Some(crate::ast::Block::Diagram {
                    kind: crate::ast::DiagramKind::Architecture,
                    ..
                })
            ) {
                self.doc.record();
                self.doc.edit_block(idx, &source);
                self.editor.active = idx;
                self.on_changed();
                self.status = "架构图已更新".to_string();
            } else {
                editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
                self.on_changed();
                self.status = "原架构图块已经不在了，改为插入新的一块".to_string();
            }
        } else {
            editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
            self.on_changed();
            self.status = "已插入架构图：点右上「编辑」可继续改".to_string();
        }
        self.architecture_dialog.open = false;
    }

    /// 绘制架构图编辑器。
    ///
    /// `detached` 保留为内部/测试开关：测试要看主 ctx 的形状时临时置 false，
    /// 正常入口一律走独立 viewport，和思维导图的打开体验一致。
    pub(crate) fn show_architecture_dialog(&mut self, ctx: &egui::Context) {
        if !self.architecture_dialog.open {
            return;
        }
        let seq = self.architecture_dialog.open_seq;
        let detached = self.architecture_dialog.detached;
        let mut open_flag = self.architecture_dialog.open;
        let mut close_child = false;
        let mut close_self = false;
        let mut confirm_self = false;
        let mut export_status: Option<String> = None;
        let pdf_engine = crate::pdf::resolve_engine(&self.config.pdf_browser_path);
        let style = markd_ui_architecture::ArchitectureStyle::from_theme(
            self.theme.bg,
            self.theme.panel,
            self.theme.text,
            self.theme.dim,
            self.theme.accent,
            self.theme.border,
            self.theme.kind.is_dark(),
        );
        {
            let d = &mut self.architecture_dialog;
            let mut content = |ui: &mut egui::Ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("架构图").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("✕").size(15.0)).frame(false),
                            )
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            close_self = true;
                        }
                        let confirm_label = if d.target_block.is_some() {
                            "更新架构图"
                        } else {
                            "插入架构图"
                        };
                        if ui.button(confirm_label).clicked() {
                            confirm_self = true;
                        }
                    });
                });
                ui.separator();

                // Ribbon 跨整个窗口：标签居中在上，功能按钮在下。
                // 不用 horizontal_centered：它会吃掉整行可用高度，后面的按钮拿不到高度。
                ui.horizontal(|ui| {
                    let tabs_width = 4.0 * 54.0;
                    ui.add_space((ui.available_width() - tabs_width).max(0.0) * 0.5);
                    for (i, label) in [
                        (0usize, "开始"),
                        (2usize, "样式"),
                        (1usize, "插入"),
                        (3usize, "导出"),
                    ] {
                        if ui.selectable_label(d.ribbon_tab == i, label).clicked() {
                            d.ribbon_tab = i;
                        }
                    }
                });
                ui.separator();
                d.draw_ribbon(ui, &style, &mut export_status);
                ui.separator();

                // 先在外层量一次工作区尺寸：Horizontal 里 available_height 会被前一个子 UI 消耗，
                // 右侧抽屉若在那里再取 available_height 会得到 0，整块都不画。
                let workspace_w = ui.available_width().max(900.0);
                let workspace_h = (ui.available_height() - ARCH_STATUS_H - 6.0).max(420.0);
                let lib_w = if d.library_open {
                    ARCH_LIB_W
                } else {
                    ARCH_EDGE_W
                };
                let drawer_w = if d.drawer_open {
                    ARCH_DRAWER_W
                } else {
                    ARCH_EDGE_W
                };
                let left_w = (workspace_w - lib_w - drawer_w - 18.0).max(360.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(lib_w, workspace_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            if !d.library_open {
                                if ui
                                    .add_sized(
                                        egui::vec2(ARCH_EDGE_W - 4.0, 28.0),
                                        egui::Button::new("›").frame(false),
                                    )
                                    .on_hover_text("展开图形库")
                                    .clicked()
                                {
                                    d.library_open = true;
                                }
                                return;
                            }
                            ui.horizontal(|ui| {
                                ui.strong("图形库");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("‹").on_hover_text("收起图形库").clicked()
                                        {
                                            d.library_open = false;
                                        }
                                    },
                                );
                            });
                            ui.separator();
                            d.draw_shape_library(ui, &style);
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        egui::vec2(left_w, workspace_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            // 中间大画布：整块剩余区域交给新 crate 的 Canvas。
                            let canvas_w = ui.available_width().max(320.0);
                            let canvas_h = ui.available_height().max(240.0);
                            let (canvas_rect, _) = ui.allocate_exact_size(
                                egui::vec2(canvas_w, canvas_h),
                                egui::Sense::hover(),
                            );
                            let mut canvas_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(canvas_rect)
                                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                            );
                            d.canvas.ghost = d.drag_preset.map(|item| {
                                markd_ui_architecture::NodeGhost {
                                    shape: item.shape,
                                    size: item.size,
                                    style: preset_style(item),
                                }
                            });
                            let canvas_response =
                                d.canvas.show(&mut canvas_ui, &mut d.graph, &style);
                            if canvas_response.open_style_panel {
                                d.ribbon_tab = 2;
                            }

                        },
                    );

                    ui.separator();

                    // 右侧抽屉：与思维导图右侧样式栏同款，可收起让画布占满。
                    ui.allocate_ui_with_layout(
                        egui::vec2(drawer_w, workspace_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            if !d.drawer_open {
                                if ui
                                    .add_sized(
                                        egui::vec2(ARCH_EDGE_W - 4.0, 28.0),
                                        egui::Button::new("‹").frame(false),
                                    )
                                    .on_hover_text("展开快捷功能")
                                    .clicked()
                                {
                                    d.drawer_open = true;
                                }
                                return;
                            }
                            egui::ScrollArea::vertical()
                                .id_salt("architecture_drawer_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.strong("快捷功能");
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button("›")
                                                    .on_hover_text("收起快捷功能")
                                                    .clicked()
                                                {
                                                    d.drawer_open = false;
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();

                                    match d.ribbon_tab {
                                0 => {
                                    ui.label("模板（替换当前图，可撤销）");
                                    for template in markd_ui_architecture::TemplateKind::all() {
                                        if ui.button(template.label()).clicked() {
                                            d.canvas.apply_template(&mut d.graph, template);
                                        }
                                    }
                                    ui.separator();
                                    ui.label(
                                        egui::RichText::new("连线：从节点圆点拖到另一个节点")
                                            .small()
                                            .weak(),
                                    );
                                    ui.label(
                                        egui::RichText::new("移动：拖节点；平移：拖空白处")
                                            .small()
                                            .weak(),
                                    );
                                }
                                1 => {
                                    ui.label("图形库已移到画布左侧");
                                    if ui.button("展开左侧图形库").clicked() {
                                        d.library_open = true;
                                    }
                                }
                                2 => {
                                    ui.label("样式面板（作用于选中节点）");
                                    let ids: Vec<_> =
                                        d.canvas.selected_nodes.iter().copied().collect();
                                    let first =
                                        ids.first().and_then(|id| d.graph.node(*id)).cloned();
                                    if let Some(node) = first {
                                        let old = node.style;
                                        let mut ov = old.clone();
                                        let mut history_pushed = false;

                                        let mut fill =
                                            ov.fill.unwrap_or_else(|| style.fill(node.shape));
                                        let response = ui.color_edit_button_srgba(&mut fill);
                                        if response.clicked() {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.fill = Some(fill);

                                        let mut stroke =
                                            ov.stroke.unwrap_or_else(|| style.stroke(node.shape));
                                        let response = ui.color_edit_button_srgba(&mut stroke);
                                        if response.clicked() && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.stroke = Some(stroke);

                                        let mut radius =
                                            ov.corner_radius.unwrap_or(style.corner_radius);
                                        let response = ui.add(
                                            egui::Slider::new(&mut radius, 0.0..=36.0).text("圆角"),
                                        );
                                        if response.drag_started() && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.corner_radius = Some(radius);

                                        let mut shadow = ov.shadow.unwrap_or(style.shadow);
                                        let response = ui.color_edit_button_srgba(&mut shadow);
                                        if response.clicked() && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.shadow = Some(shadow);

                                        let mut font = ov.font_size.unwrap_or(style.font_size);
                                        let response = ui.add(
                                            egui::Slider::new(&mut font, 10.0..=28.0).text("字号"),
                                        );
                                        if response.drag_started() && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.font_size = Some(font);

                                        if ov != old {
                                            if !history_pushed {
                                                d.canvas.push_history(&d.graph);
                                            }
                                            for id in ids {
                                                if let Some(node) = d.graph.node_mut(id) {
                                                    node.style = ov.clone();
                                                }
                                            }
                                        }
                                    } else {
                                        ui.label(
                                            egui::RichText::new(
                                                "先选中节点，再调填充/描边/圆角/阴影/字号",
                                            )
                                            .small()
                                            .weak(),
                                        );
                                    }

                                    ui.separator();
                                    ui.label("格式刷");
                                    ui.horizontal(|ui| {
                                        if ui.button("取样式").clicked() {
                                            d.canvas.copy_style_from_selection(&d.graph);
                                        }
                                        if ui.button("刷样式").clicked() {
                                            d.canvas.apply_style_brush(&mut d.graph);
                                        }
                                        if ui.button("清样式").clicked() {
                                            d.canvas.clear_node_style(&mut d.graph);
                                        }
                                    });
                                }
                                3 => {
                                    ui.label("文件导出");
                                    let svg = d.graph.to_svg(&style, true);
                                    if ui.button("导出 SVG（内嵌源码）").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_file_name("architecture.svg")
                                            .add_filter("SVG", &["svg"])
                                            .save_file()
                                        {
                                            export_status = Some(match std::fs::write(&path, svg.as_bytes()) {
                                                Ok(()) => format!("已导出 SVG：{}", path.display()),
                                                Err(err) => format!("导出 SVG 失败：{err}"),
                                            });
                                        }
                                    }
                                    if ui.button("导出 PNG（2x）").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_file_name("architecture.png")
                                            .add_filter("PNG", &["png"])
                                            .save_file()
                                        {
                                            let result = markd_ui_architecture::export_png(&svg, 2.0)
                                                .and_then(|bytes| std::fs::write(&path, bytes).ok());
                                            export_status = Some(match result {
                                                Some(()) => format!("已导出 PNG：{}", path.display()),
                                                None => "导出 PNG 失败：无法渲染".to_string(),
                                            });
                                        }
                                    }
                                    if ui.button("导出 PDF").clicked() {
                                        if let Some(engine) = pdf_engine.as_ref() {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .set_file_name("architecture.pdf")
                                                .add_filter("PDF", &["pdf"])
                                                .save_file()
                                            {
                                                let html = format!(
                                                    "<!doctype html><meta charset=\"utf-8\"><style>body{{margin:0}}svg{{display:block}}</style>{svg}"
                                                );
                                                let request = crate::pdf::PdfRequest {
                                                    source: html,
                                                    title: "架构图".to_string(),
                                                    target: path.clone(),
                                                    base_dir: None,
                                                    engine: engine.to_string_lossy().into_owned(),
                                                };
                                                export_status = Some(
                                                    match crate::pdf::convert(request, || false) {
                                                        Ok(_) => format!("已导出 PDF：{}", path.display()),
                                                        Err(err) => format!("导出 PDF 失败：{err}"),
                                                    },
                                                );
                                            }
                                        } else {
                                            export_status =
                                                Some("未找到 PDF 引擎，请在设置里指定浏览器".to_string());
                                        }
                                    }
                                    if ui.button("导出源码（.md）").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_file_name("architecture.md")
                                            .add_filter("Markdown", &["md"])
                                            .save_file()
                                        {
                                            let source = format!(
                                                "```architecture\n{}\n```\n",
                                                d.graph.to_source()
                                            );
                                            export_status = Some(
                                                match std::fs::write(&path, source.as_bytes()) {
                                                    Ok(()) => format!("已导出源码：{}", path.display()),
                                                    Err(err) => format!("导出源码失败：{err}"),
                                                },
                                            );
                                        }
                                    }

                                    ui.separator();
                                    ui.label("Mermaid 互转");
                                    ui.add_sized(
                                        egui::vec2(190.0, 160.0),
                                        egui::TextEdit::multiline(&mut d.mermaid_text)
                                            .desired_rows(8)
                                            .hint_text("flowchart LR ..."),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.button("从 Mermaid 导入").clicked() {
                                            d.canvas.push_history(&d.graph);
                                            d.graph = markd_ui_architecture::ArchitectureGraph::from_mermaid(
                                                &d.mermaid_text,
                                            );
                                            d.canvas.clear_selection();
                                        }
                                        if ui.button("导出 Mermaid").clicked() {
                                            d.mermaid_text = d.graph.to_mermaid();
                                        }
                                    });
                                }
                                _ => {
                                    ui.label("未知页签");
                                }
                            }

                            ui.separator();
                            ui.label("选中节点");
                            let rename_request = d.canvas.take_rename_request();
                            if let Some(id) = d.canvas.selected {
                                let mut gained_focus = false;
                                if let Some(node) = d.graph.node_mut(id) {
                                    let response = ui.text_edit_singleline(&mut node.text);
                                    gained_focus = response.gained_focus();
                                    if rename_request == Some(id) {
                                        response.request_focus();
                                    }
                                }
                                if gained_focus {
                                    d.canvas.push_history(&d.graph);
                                }

                                if let Some(node) = d.graph.node(id).cloned() {
                                    ui.label("属性面板");
                                    let mut shape = node.shape;
                                    egui::ComboBox::from_label("形状")
                                        .selected_text(shape.label())
                                        .show_ui(ui, |ui| {
                                            for s in markd_ui_architecture::NodeShape::all() {
                                                ui.selectable_value(&mut shape, s, s.label());
                                            }
                                        });
                                    if shape != node.shape {
                                        d.canvas.push_history(&d.graph);
                                        if let Some(n) = d.graph.node_mut(id) {
                                            n.shape = shape;
                                        }
                                    }

                                    let (mut x, mut y) = (node.pos.x, node.pos.y);
                                    let (mut w, mut h) = (node.size.x, node.size.y);
                                    let mut drag_history = false;
                                    ui.horizontal(|ui| {
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut x).speed(1.0).prefix("X "))
                                            .drag_started();
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut y).speed(1.0).prefix("Y "))
                                            .drag_started();
                                    });
                                    ui.horizontal(|ui| {
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut w).speed(1.0).prefix("宽 "))
                                            .drag_started();
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut h).speed(1.0).prefix("高 "))
                                            .drag_started();
                                    });
                                    if drag_history {
                                        d.canvas.push_history(&d.graph);
                                    }
                                    if x != node.pos.x
                                        || y != node.pos.y
                                        || w != node.size.x
                                        || h != node.size.y
                                    {
                                        if let Some(n) = d.graph.node_mut(id) {
                                            n.pos = egui::vec2(x, y);
                                            n.size = egui::vec2(w.max(48.0), h.max(32.0));
                                        }
                                    }

                                    ui.horizontal(|ui| {
                                        if ui.button("编辑样式").clicked() {
                                            d.ribbon_tab = 2;
                                        }
                                        if ui.button("复制节点").clicked() {
                                            d.canvas.copy_selection(&d.graph);
                                        }
                                    });
                                }
                                if ui.button("删除选中").clicked() {
                                    d.canvas.delete_selected_node(&mut d.graph);
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new("点画布上的节点后可改名或删除")
                                        .small()
                                        .weak(),
                                );
                            }

                            ui.separator();
                            ui.label("多选排版");
                            let selected_ids: Vec<_> =
                                d.canvas.selected_nodes.iter().copied().collect();
                            ui.horizontal(|ui| {
                                for (label, mode) in [
                                    ("左对齐", markd_ui_architecture::AlignMode::Left),
                                    ("居中对齐", markd_ui_architecture::AlignMode::CenterX),
                                    ("右对齐", markd_ui_architecture::AlignMode::Right),
                                    ("顶对齐", markd_ui_architecture::AlignMode::Top),
                                    ("垂直居中", markd_ui_architecture::AlignMode::CenterY),
                                    ("底对齐", markd_ui_architecture::AlignMode::Bottom),
                                ] {
                                    if ui
                                        .add_enabled(
                                            selected_ids.len() >= 2,
                                            egui::Button::new(label),
                                        )
                                        .clicked()
                                    {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.align_nodes(&selected_ids, mode);
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        selected_ids.len() >= 3,
                                        egui::Button::new("水平等距"),
                                    )
                                    .clicked()
                                {
                                    d.canvas.push_history(&d.graph);
                                    d.graph.distribute_nodes(&selected_ids, true);
                                }
                                if ui
                                    .add_enabled(
                                        selected_ids.len() >= 3,
                                        egui::Button::new("垂直等距"),
                                    )
                                    .clicked()
                                {
                                    d.canvas.push_history(&d.graph);
                                    d.graph.distribute_nodes(&selected_ids, false);
                                }
                            });

                            ui.separator();
                            ui.label("选中连线");
                            let edge_pair = d.canvas.selected_edge.as_ref().map(|e| (e.from, e.to));
                            if let Some((from, to)) = edge_pair {
                                if let Some(mut edge) = d
                                    .graph
                                    .edges()
                                    .iter()
                                    .find(|e| e.from == from && e.to == to)
                                    .cloned()
                                {
                                    let mut style = edge.style;
                                    egui::ComboBox::from_label("走线")
                                        .selected_text(style.label())
                                        .show_ui(ui, |ui| {
                                            for s in markd_ui_architecture::EdgeStyle::all() {
                                                ui.selectable_value(&mut style, s, s.label());
                                            }
                                        });
                                    if style != edge.style {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.set_edge_style(from, to, style);
                                        edge.style = style;
                                    }

                                    let mut arrow = edge.arrow;
                                    egui::ComboBox::from_label("箭头")
                                        .selected_text(arrow.label())
                                        .show_ui(ui, |ui| {
                                            for a in markd_ui_architecture::ArrowEnd::all() {
                                                ui.selectable_value(&mut arrow, a, a.label());
                                            }
                                        });
                                    if arrow != edge.arrow {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.set_edge_arrow(from, to, arrow);
                                        edge.arrow = arrow;
                                    }

                                    let mut avoid = edge.avoid_obstacles;
                                    if ui.checkbox(&mut avoid, "自动绕开节点").clicked() {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.set_edge_avoid_obstacles(from, to, avoid);
                                        edge.avoid_obstacles = avoid;
                                    }

                                    let before_label = edge.label.clone();
                                    let mut label_gained_focus = false;
                                    ui.horizontal(|ui| {
                                        ui.label("标签");
                                        label_gained_focus =
                                            ui.text_edit_singleline(&mut edge.label).gained_focus();
                                    });
                                    if label_gained_focus {
                                        d.canvas.push_history(&d.graph);
                                    }
                                    if edge.label != before_label {
                                        d.graph.set_edge_label(from, to, edge.label.clone());
                                    }
                                }
                                ui.horizontal(|ui| {
                                    if ui.button("加拐点").clicked() {
                                        d.canvas.push_history(&d.graph);
                                        let mid = d
                                            .graph
                                            .edges()
                                            .iter()
                                            .find(|e| e.from == from && e.to == to)
                                            .and_then(|e| {
                                                markd_ui_architecture::edge_route(&d.graph, e)
                                            })
                                            .map(|r| {
                                                markd_ui_architecture::route_midpoint(&r).to_vec2()
                                            });
                                        if let Some(mid) = mid {
                                            d.graph.add_waypoint(from, to, mid);
                                        }
                                    }
                                    if ui.button("清拐点").clicked() {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.clear_waypoints(from, to);
                                    }
                                });
                            } else {
                                ui.label("点画布上的连线后可改样式、标签与拐点");
                            }
                            let has_edge = d.canvas.selected_edge.is_some();
                                    if ui
                                        .add_enabled(has_edge, egui::Button::new("删除选中连线"))
                                        .clicked()
                                    {
                                        d.canvas.delete_selected_edge(&mut d.graph);
                                    }
                                });
                        },
                    );
                });

                ui.separator();
                d.draw_status_bar(ui);

                // 图标从侧栏拖出，松手时按画布世界坐标落点；落在抽屉上则取消。
                if let Some(item) = d.drag_preset {
                    let released = ui.ctx().input(|i| i.pointer.primary_released());
                    if released {
                        let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
                        if let (Some(rect), Some(p)) = (d.canvas.last_rect, pointer) {
                            if rect.contains(p) {
                                let world = d.canvas.screen_to_world(rect.min, p);
                                d.canvas.add_preset_at(
                                    &mut d.graph,
                                    world,
                                    item.text,
                                    item.shape,
                                    item.size,
                                    preset_style(item),
                                );
                            }
                        }
                        d.drag_preset = None;
                        d.canvas.ghost = None;
                    }
                }
            };

            if detached {
                let viewport_id = egui::ViewportId::from_hash_of("markd_architecture_viewport");
                let builder = egui::ViewportBuilder::default()
                    .with_title("架构图")
                    .with_inner_size([1100.0, 680.0])
                    .with_min_inner_size([860.0, 520.0])
                    .with_resizable(true);
                ctx.show_viewport_immediate(viewport_id, builder, |vctx, _| {
                    let info = vctx.input(|i| i.viewport().clone());
                    // 子 viewport 的关闭请求必须从 vctx 读；从主 ctx 读会把主窗口关闭误判到这里。
                    if info.close_requested() {
                        close_child = true;
                        return;
                    }
                    // 原生子窗口默认清屏色是黑的，先铺一层底色避免边缘黑边。
                    let bg = vctx.style().visuals.window_fill;
                    vctx.layer_painter(egui::LayerId::background()).rect_filled(
                        vctx.content_rect(),
                        0.0,
                        bg,
                    );
                    egui::CentralPanel::default().show(vctx, |ui| content(ui));
                });
            } else {
                egui::Window::new("架构图")
                    .id(egui::Id::NULL.with("markd_architecture").with(seq))
                    .open(&mut open_flag)
                    .default_size(egui::vec2(1100.0, 680.0))
                    .min_size(egui::vec2(860.0, 520.0))
                    .resizable(true)
                    .collapsible(false)
                    .show(ctx, |ui| content(ui));
                close_self = !open_flag;
            }
        }
        if let Some(msg) = export_status {
            self.status = msg;
        }
        if confirm_self {
            self.confirm_architecture_dialog();
        }
        if close_child || close_self {
            self.architecture_dialog.open = false;
            self.architecture_dialog.detached = false;
        }
    }
}
