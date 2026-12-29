//! 代码块块级工作台 UI：功能栏、设置浮层、语言模糊搜索、行号/断点预留边距。
//!
//! 视觉与交互对齐参考网页 `markdown-toolbar.html` 的 CB_START 段落：
//! 44px 顶部功能条（代码图标 + 复制 / 删除 / 折叠 / 设置），语言按钮在盒子右下角悬浮，
//! 全部操作按钮共用同一套 32px 胶囊尺寸与状态色；折叠态只收起代码正文、功能栏全部保留，
//! 正文只显示首行代码（整行可点展开），不显示其余行或摘要条。
//! 收起功能栏后的右上角最小控制簇，306px 设置浮层与 368px 语言搜索浮层。

use super::codeblock::*;
use crate::frames::CODE_SHELL_PAD;
use crate::lang_icons::{chip_badge_style, paint_lang_badge, row_badge_style};
use egui::{
    Align, Align2, Color32, CursorIcon, FontFamily, FontId, Order, Pos2, Rect, Sense, Stroke,
    StrokeKind, UiBuilder, Vec2,
};
use markd_core::ast::CodeGroupItem;
use markd_core::theme::Theme;
use markd_ui_shared::Action;
use std::collections::HashMap;

pub const CODE_PREFS_ID: &str = "markd_code_prefs";

/// 由 app 层每帧注入到 egui 上下文内存的代码块全局偏好。
#[derive(Clone, Debug)]
pub struct CodePrefs {
    pub show_toolbar: bool,
    pub show_line_numbers: bool,
    pub recent: Vec<String>,
    /// 每个块下标的断点/书签行（1 起）。
    pub marks: HashMap<usize, Vec<usize>>,
    pub wrap: bool,
    /// 代码块盒子底部阴影大小倍率（设置页 0%–200%，1.0 为网页默认）。
    pub shadow_scale: f32,
    /// 折叠时是否保留前 N 行预览。
    pub fold_preview: bool,
    /// 折叠时保留的预览行数（1–50，默认 10）。
    pub fold_preview_lines: usize,
    /// 敏感信息遮蔽总开关。
    pub mask_enabled: bool,
    /// 自动识别常见密钥 / Token 并遮蔽；关闭后仅遮蔽显式 `markd:mask` 行。
    pub mask_auto: bool,
}

impl Default for CodePrefs {
    fn default() -> Self {
        Self {
            show_toolbar: true,
            show_line_numbers: false,
            recent: default_recent_langs(),
            marks: HashMap::new(),
            wrap: true,
            shadow_scale: 1.0,
            fold_preview: true,
            fold_preview_lines: 10,
            mask_enabled: true,
            mask_auto: true,
        }
    }
}

impl CodePrefs {
    /// 当前偏好对应的代码遮蔽选项。
    pub fn mask_options(&self) -> markd_core::code_mask::MaskOptions {
        markd_core::code_mask::MaskOptions {
            enabled: self.mask_enabled,
            auto_detect: self.mask_auto,
        }
    }
}

pub fn set_code_prefs(ctx: &egui::Context, prefs: CodePrefs) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(CODE_PREFS_ID), prefs));
}

pub fn code_prefs(ctx: &egui::Context) -> CodePrefs {
    ctx.data(|d| d.get_temp::<CodePrefs>(egui::Id::unique(CODE_PREFS_ID)))
        .unwrap_or_default()
}

#[derive(Clone)]
struct CodePopState {
    lang_for: Option<usize>,
    set_for: Option<usize>,
    lang_anchor: Rect,
    /// 语言浮层是否以锚点右缘对齐（代码块右下角按钮用；代码组标签仍左对齐）。
    lang_align_right: bool,
    set_anchor: Rect,
    lang_query: String,
    lang_focus: bool,
    lang_active: i32,
    copy_until: HashMap<usize, f64>,
    /// 设置轻弹窗打开时刻（秒），用于 1:1 复刻网页的缩放 / 上移 / 淡入动画。
    set_open_at: Option<f64>,
    /// 公式设置浮层里正在编辑编号的块下标。
    formula_num_for: Option<usize>,
    /// 编号输入框草稿 / 最近一次已写入源码的编号。
    formula_num_text: String,
    formula_num_committed: String,
    /// 打开「显示编号」后把焦点自动交给编号输入框。
    formula_num_focus: bool,
    /// 代码组语言按钮（激活标签）右键弹出的分组操作菜单。
    group_menu: Option<GroupMenuState>,
}

/// 代码组语言按钮右键菜单状态（对应网页 `#cbMenu`）。
#[derive(Clone, Debug)]
struct GroupMenuState {
    idx: usize,
    active: usize,
    total: usize,
    lang: String,
    /// 右键点击位置（屏幕坐标）。
    pos: Pos2,
    /// 菜单实际矩形（上一帧绘制结果，用于判断外部点击）。
    rect: Rect,
    /// 打开时刻（秒），驱动 180ms 淡入 + 缩放上移动画。
    opened_at: f64,
    /// 关闭动画起始时刻（秒）。
    closed_at: f64,
    /// 刚由右键打开：本帧不把触发点击当成「外部点击」而立刻关掉。
    fresh: bool,
    /// 正在执行关闭动画；透明度归零后从状态里移除。
    closing: bool,
}

impl Default for CodePopState {
    fn default() -> Self {
        Self {
            lang_for: None,
            set_for: None,
            lang_anchor: Rect::NOTHING,
            lang_align_right: false,
            set_anchor: Rect::NOTHING,
            lang_query: String::new(),
            lang_focus: false,
            lang_active: -1,
            copy_until: HashMap::new(),
            set_open_at: None,
            formula_num_for: None,
            formula_num_text: String::new(),
            formula_num_committed: String::new(),
            formula_num_focus: false,
            group_menu: None,
        }
    }
}

fn hover_tip(ui: &egui::Ui, rect: Rect, text: impl Into<egui::WidgetText>) {
    if rect == Rect::NOTHING || !ui.rect_contains_pointer(rect) {
        return;
    }
    let id = ui.make_persistent_id(("cb_hover_tip", rect.min.x.to_bits(), rect.min.y.to_bits()));
    ui.interact(rect, id, Sense::hover()).on_hover_text(text);
}

fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// 测试支持：语言按钮每帧记录（矩形, 浮层是否打开, 本帧是否被点, 线程）。
#[cfg(any(test, feature = "test-support"))]
pub static CODE_LANG_TRACE: std::sync::Mutex<Vec<(Rect, bool, bool, std::thread::ThreadId)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(any(test, feature = "test-support"))]
fn trace_lang_button(rect: Rect, open: bool, clicked: bool) {
    if let Ok(mut t) = CODE_LANG_TRACE.lock() {
        t.push((rect, open, clicked, std::thread::current().id()));
    }
}
#[cfg(not(any(test, feature = "test-support")))]
fn trace_lang_button(_rect: Rect, _open: bool, _clicked: bool) {}

/// 测试支持：操作悬浮盒每帧记录（矩形, 是否可见, 线程）。
#[cfg(any(test, feature = "test-support"))]
pub static CODE_ACT_TRACE: std::sync::Mutex<Vec<(Rect, bool, std::thread::ThreadId)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(any(test, feature = "test-support"))]
fn trace_act_box(rect: Rect, visible: bool) {
    if let Ok(mut t) = CODE_ACT_TRACE.lock() {
        t.push((rect, visible, std::thread::current().id()));
    }
}
#[cfg(not(any(test, feature = "test-support")))]
fn trace_act_box(_rect: Rect, _visible: bool) {}

fn pop_id() -> egui::Id {
    egui::Id::unique("markd_code_pop_state")
}

fn pop_state(ctx: &egui::Context) -> CodePopState {
    ctx.data(|d| d.get_temp::<CodePopState>(pop_id()))
        .unwrap_or_default()
}

fn save_pop(ctx: &egui::Context, st: &CodePopState) {
    ctx.data_mut(|d| d.insert_temp(pop_id(), st.clone()));
}

/// 代码块的语言搜索/设置浮层是否有任意一个打开。
pub fn code_popover_open(ctx: &egui::Context) -> bool {
    let st = pop_state(ctx);
    st.lang_for.is_some() || st.set_for.is_some()
}

fn close_lang(st: &mut CodePopState) {
    st.lang_for = None;
    st.lang_anchor = Rect::NOTHING;
    st.lang_align_right = false;
    st.lang_query.clear();
    st.lang_focus = false;
    st.lang_active = 0;
}

fn close_set(st: &mut CodePopState) {
    st.set_for = None;
    st.set_open_at = None;
    st.formula_num_for = None;
    st.formula_num_text.clear();
    st.formula_num_committed.clear();
    st.formula_num_focus = false;
}

// ---------------------------------------------------------------------------
// 配色面板（网页 --cb-* 变量）
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[derive(Clone, Copy)]
struct CP {
    card: Color32,
    surface: Color32,
    ink: Color32,
    soft: Color32,
    muted: Color32,
    line: Color32,
    line_strong: Color32,
    pill: Color32,
    pill_line: Color32,
    hover: Color32,
    a: Color32,
    a2: Color32,
    a_soft: Color32,
    ok: Color32,
    ok_soft: Color32,
    danger: Color32,
    danger_soft: Color32,
    gutter: Color32,
    gutter_line: Color32,
    dark: bool,
}

#[allow(dead_code)]
fn c(rgb: u32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a)
}

fn pal(dark: bool) -> CP {
    if dark {
        CP {
            card: Color32::from_rgb(0x15, 0x1c, 0x30),
            surface: Color32::from_rgb(0x14, 0x1b, 0x30),
            ink: Color32::from_rgb(0xf0, 0xf3, 0xff),
            soft: Color32::from_rgb(0xb6, 0xc0, 0xd9),
            muted: Color32::from_rgb(0x7f, 0x8a, 0xa7),
            line: Color32::from_rgba_unmultiplied(255, 255, 255, 23),
            line_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 43),
            pill: Color32::from_rgba_unmultiplied(255, 255, 255, 15),
            pill_line: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            hover: Color32::from_rgba_unmultiplied(139, 147, 255, 31),
            a: Color32::from_rgb(0x9a, 0xa2, 0xff),
            a2: Color32::from_rgb(0xb7, 0x9c, 0xff),
            a_soft: Color32::from_rgba_unmultiplied(139, 147, 255, 38),
            ok: Color32::from_rgb(0x4a, 0xde, 0x80),
            ok_soft: Color32::from_rgba_unmultiplied(74, 222, 128, 31),
            danger: Color32::from_rgb(0xfb, 0x71, 0x85),
            danger_soft: Color32::from_rgba_unmultiplied(251, 113, 133, 33),
            gutter: Color32::from_rgba_unmultiplied(255, 255, 255, 8),
            // 行号栏与代码区之间的主题色竖线：用可见的强调色而不是几乎看不见的灰线。
            gutter_line: Color32::from_rgba_unmultiplied(154, 162, 255, 92),
            dark: true,
        }
    } else {
        CP {
            card: Color32::from_rgb(0xff, 0xff, 0xff),
            surface: Color32::from_rgb(0xf8, 0xfa, 0xff),
            ink: Color32::from_rgb(0x1a, 0x24, 0x38),
            soft: Color32::from_rgb(0x55, 0x61, 0x7b),
            muted: Color32::from_rgb(0x8b, 0x95, 0xad),
            line: Color32::from_rgba_unmultiplied(27, 34, 51, 26),
            line_strong: Color32::from_rgba_unmultiplied(27, 34, 51, 43),
            pill: Color32::from_rgb(0xf0, 0xf3, 0xfb),
            pill_line: Color32::from_rgba_unmultiplied(27, 34, 51, 26),
            hover: Color32::from_rgb(0xf3, 0xf5, 0xfe),
            a: Color32::from_rgb(0x63, 0x66, 0xf1),
            a2: Color32::from_rgb(0x8b, 0x5c, 0xf6),
            a_soft: Color32::from_rgba_unmultiplied(99, 102, 241, 26),
            ok: Color32::from_rgb(0x0f, 0x9f, 0x6e),
            ok_soft: Color32::from_rgba_unmultiplied(16, 185, 129, 26),
            danger: Color32::from_rgb(0xe1, 0x1d, 0x48),
            danger_soft: Color32::from_rgba_unmultiplied(225, 29, 72, 22),
            gutter: Color32::from_rgb(0xf6, 0xf8, 0xfe),
            // 行号栏与代码区之间的主题色竖线：用可见的强调色而不是几乎看不见的灰线。
            gutter_line: Color32::from_rgba_unmultiplied(99, 102, 241, 88),
            dark: false,
        }
    }
}

// ---------------------------------------------------------------------------
// 图标（24 网格线稿，近似网页 SVG）
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum Ic {
    Code,
    Chev,
    ChevRight,
    Wrap,
    LineNums,
    Copy,
    Check,
    Trash,
    Fold,
    Edit,
    Gear,
    Search,
    Clock,
    Globe,
    X,
    Sparkle,
    Info,
    FoldAll,
    ExpandAll,
    ListLines,
    Group,
    Plus,
    Minus,
    Image,
}

fn icon_pts(o: Pos2, s: f32, x: f32, y: f32) -> Pos2 {
    Pos2::new(o.x + x * s, o.y + y * s)
}

fn paint_ic(p: &egui::Painter, rect: Rect, ic: Ic, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let o = Pos2::new(rect.center().x - 12.0 * s, rect.center().y - 12.0 * s);
    let pt = |x: f32, y: f32| icon_pts(o, s, x, y);
    let st = Stroke::new((1.9 * s).max(1.0), color);
    let seg = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([pt(a.0, a.1), pt(b.0, b.1)], st);
    };
    match ic {
        Ic::Code => {
            let r = Rect::from_min_max(pt(3.0, 4.0), pt(21.0, 20.0));
            p.rect_stroke(
                r,
                egui::CornerRadius::same((2.0 * s) as u8),
                st,
                StrokeKind::Inside,
            );
            let pl = |v: &[(f32, f32)]| {
                p.add(egui::Shape::line(
                    v.iter().map(|(x, y)| pt(*x, *y)).collect(),
                    st,
                ))
            };
            pl(&[(9.0, 9.0), (7.0, 12.0), (9.0, 15.0)]);
            pl(&[(15.0, 9.0), (17.0, 12.0), (15.0, 15.0)]);
        }
        Ic::Chev => {
            p.add(egui::Shape::line(
                vec![pt(6.0, 9.0), pt(12.0, 15.0), pt(18.0, 9.0)],
                st,
            ));
        }
        Ic::ChevRight => {
            p.add(egui::Shape::line(
                vec![pt(9.0, 6.0), pt(15.0, 12.0), pt(9.0, 18.0)],
                st,
            ));
        }
        Ic::Wrap => {
            // 自动换行：首行向右折回，折回的箭头指向左侧；末行从左边继续。
            seg((3.8, 7.2), (16.4, 7.2));
            p.add(egui::Shape::line(
                vec![
                    pt(16.4, 7.2),
                    pt(19.3, 8.6),
                    pt(19.6, 10.4),
                    pt(19.3, 12.2),
                    pt(16.4, 13.6),
                    pt(8.0, 13.6),
                ],
                st,
            ));
            p.add(egui::Shape::line(
                vec![pt(10.8, 10.8), pt(8.0, 13.6), pt(10.8, 16.4)],
                st,
            ));
            seg((3.8, 18.9), (13.2, 18.9));
        }
        Ic::LineNums => {
            for (y, x0) in [(6.0, 9.0), (12.0, 9.0), (18.0, 9.0)] {
                seg((x0, y), (21.0, y));
            }
            for y in [6.0, 12.0, 18.0] {
                seg((4.0, y), (5.5, y));
            }
        }
        Ic::Copy => {
            let r1 = Rect::from_min_max(pt(8.0, 8.0), pt(20.0, 20.0));
            p.rect_stroke(
                r1,
                egui::CornerRadius::same((2.4 * s) as u8),
                st,
                StrokeKind::Inside,
            );
            p.add(egui::Shape::line(
                vec![
                    pt(16.0, 8.0),
                    pt(16.0, 6.4),
                    pt(13.6, 4.0),
                    pt(6.4, 4.0),
                    pt(4.0, 6.4),
                    pt(4.0, 13.6),
                    pt(6.4, 16.0),
                    pt(8.0, 16.0),
                ],
                st,
            ));
        }
        Ic::Check => {
            p.add(egui::Shape::line(
                vec![pt(5.0, 12.5), pt(9.4, 17.0), pt(19.0, 7.0)],
                st,
            ));
        }
        Ic::Image => {
            // 图片导出：圆角相框 + 太阳圆点 + 山形折线。
            let r = Rect::from_min_max(pt(3.2, 4.8), pt(20.8, 19.2));
            p.rect_stroke(
                r,
                egui::CornerRadius::same((2.6 * s) as u8),
                st,
                StrokeKind::Inside,
            );
            p.circle_filled(pt(8.4, 9.4), 1.55 * s, color);
            p.add(egui::Shape::line(
                vec![
                    pt(5.2, 17.2),
                    pt(10.0, 12.4),
                    pt(13.2, 15.4),
                    pt(16.2, 12.6),
                    pt(19.4, 15.8),
                ],
                st,
            ));
        }
        Ic::Trash => {
            seg((4.0, 7.0), (20.0, 7.0));
            p.add(egui::Shape::line(
                vec![pt(9.0, 7.0), pt(9.0, 4.5), pt(15.0, 4.5), pt(15.0, 7.0)],
                st,
            ));
            p.add(egui::Shape::line(
                vec![pt(6.0, 7.0), pt(7.0, 20.0), pt(17.0, 20.0), pt(18.0, 7.0)],
                st,
            ));
            seg((10.0, 11.0), (10.0, 16.5));
            seg((14.0, 11.0), (14.0, 16.5));
        }
        Ic::Fold => {
            p.add(egui::Shape::line(
                vec![pt(7.0, 14.0), pt(12.0, 9.0), pt(17.0, 14.0)],
                st,
            ));
            seg((7.0, 18.0), (17.0, 18.0));
        }
        Ic::Edit => {
            // 铅笔：斜向笔杆 + 笔尖 + 底部短横线。
            p.add(egui::Shape::line(
                vec![
                    pt(4.0, 20.0),
                    pt(5.2, 15.2),
                    pt(15.8, 4.6),
                    pt(19.4, 8.2),
                    pt(8.8, 18.8),
                    pt(4.0, 20.0),
                ],
                st,
            ));
            seg((14.0, 6.4), (17.6, 10.0));
        }
        Ic::Gear => {
            p.circle_stroke(pt(12.0, 12.0), 3.1 * s, st);
            p.circle_stroke(
                pt(12.0, 12.0),
                7.2 * s,
                Stroke::new((1.5 * s).max(1.0), color),
            );
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (dx, dy) = (a.cos(), a.sin());
                seg(
                    (12.0 + dx * 7.2, 12.0 + dy * 7.2),
                    (12.0 + dx * 9.5, 12.0 + dy * 9.5),
                );
            }
        }
        Ic::Search => {
            p.circle_stroke(pt(11.0, 11.0), 7.0 * s, st);
            seg((16.0, 16.0), (20.0, 20.0));
        }
        Ic::Clock => {
            p.circle_stroke(pt(12.0, 12.0), 8.5 * s, st);
            p.add(egui::Shape::line(
                vec![pt(12.0, 7.5), pt(12.0, 12.5), pt(15.0, 14.3)],
                st,
            ));
        }
        Ic::Globe => {
            p.circle_stroke(pt(12.0, 12.0), 8.5 * s, st);
            seg((3.5, 12.0), (20.5, 12.0));
            p.add(egui::Shape::line(
                vec![
                    pt(12.0, 3.5),
                    pt(15.5, 12.0),
                    pt(12.0, 20.5),
                    pt(8.5, 12.0),
                    pt(12.0, 3.5),
                ],
                st,
            ));
        }
        Ic::X => {
            seg((6.0, 6.0), (18.0, 18.0));
            seg((18.0, 6.0), (6.0, 18.0));
        }
        Ic::Sparkle => {
            p.add(egui::Shape::line(
                vec![
                    pt(12.0, 3.0),
                    pt(13.7, 7.6),
                    pt(18.3, 9.0),
                    pt(13.7, 10.4),
                    pt(12.0, 15.0),
                    pt(10.3, 10.4),
                    pt(5.7, 9.0),
                    pt(10.3, 7.6),
                    pt(12.0, 3.0),
                ],
                st,
            ));
            p.add(egui::Shape::line(
                vec![
                    pt(19.0, 14.5),
                    pt(19.8, 16.7),
                    pt(22.0, 17.5),
                    pt(19.8, 18.3),
                    pt(19.0, 20.5),
                    pt(18.2, 18.3),
                    pt(16.0, 17.5),
                    pt(18.2, 16.7),
                    pt(19.0, 14.5),
                ],
                st,
            ));
        }
        Ic::Info => {
            p.circle_stroke(pt(12.0, 12.0), 9.0 * s, st);
            seg((12.0, 11.0), (12.0, 16.0));
            p.circle_filled(pt(12.0, 8.0), (1.1 * s).max(0.8), color);
        }
        Ic::FoldAll => {
            p.add(egui::Shape::line(
                vec![pt(7.0, 14.0), pt(12.0, 9.0), pt(17.0, 14.0)],
                st,
            ));
            seg((7.0, 18.0), (17.0, 18.0));
        }
        Ic::ExpandAll => {
            p.add(egui::Shape::line(
                vec![pt(7.0, 10.0), pt(12.0, 15.0), pt(17.0, 10.0)],
                st,
            ));
            seg((7.0, 6.0), (17.0, 6.0));
        }
        Ic::ListLines => {
            seg((5.0, 7.0), (19.0, 7.0));
            seg((5.0, 12.0), (14.0, 12.0));
            seg((5.0, 17.0), (11.0, 17.0));
        }
        Ic::Group => {
            // 参考网页 CB_IC.group：三层叠放的菱形分组图标。
            let pl = |v: &[(f32, f32)]| {
                p.add(egui::Shape::line(
                    v.iter().map(|(x, y)| pt(*x, *y)).collect(),
                    st,
                ))
            };
            pl(&[
                (12.0, 3.2),
                (3.4, 7.6),
                (12.0, 12.0),
                (20.6, 7.6),
                (12.0, 3.2),
            ]);
            pl(&[(4.0, 12.0), (12.0, 16.1), (20.0, 12.0)]);
            pl(&[(4.0, 16.4), (12.0, 20.5), (20.0, 16.4)]);
        }
        Ic::Plus => {
            // 参考网页 CB_IC.plus：24 网格、2.3 描边、5.5–18.5。
            let st = Stroke::new((2.3 * s).max(1.0), color);
            p.line_segment([pt(12.0, 5.5), pt(12.0, 18.5)], st);
            p.line_segment([pt(5.5, 12.0), pt(18.5, 12.0)], st);
        }
        Ic::Minus => {
            let st = Stroke::new((2.3 * s).max(1.0), color);
            p.line_segment([pt(5.5, 12.0), pt(18.5, 12.0)], st);
        }
    }
}

fn text_w(p: &egui::Painter, text: &str, font: FontId) -> f32 {
    p.layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-bold".into()))
}

fn prop(size: f32) -> FontId {
    FontId::proportional(size)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

#[allow(dead_code)]
fn grad_rect(p: &egui::Painter, rect: Rect, c0: Color32, c1: Color32) {
    // 简单水平渐变：用两段叠加近似（左纯色 → 中混合 → 右纯色）。
    let mid = Pos2::new(rect.center().x, rect.center().y);
    let w = rect.width();
    let h = rect.height();
    let left = Rect::from_min_size(rect.min, Vec2::new(w * 0.5, h));
    let right = Rect::from_min_size(Pos2::new(mid.x, rect.top()), Vec2::new(w * 0.5, h));
    let lc = lerp(c0, c1, 0.25);
    let rc = lerp(c0, c1, 0.75);
    p.rect_filled(left, 0.0, lc);
    p.rect_filled(right, 0.0, rc);
}

fn gradient_square(p: &egui::Painter, rect: Rect, radius: u8, c0: Color32, c1: Color32) {
    // 先画圆角底，再叠一层右边半透明渐变，近似 linear-gradient(145deg)。
    p.rect_filled(rect, egui::CornerRadius::same(radius), c0);
    let r2 = rect.shrink(0.5);
    p.rect_filled(
        Rect::from_min_max(Pos2::new(r2.center().x, r2.top()), r2.max),
        egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: radius,
            se: radius,
        },
        Color32::from_rgba_unmultiplied(c1.r(), c1.g(), c1.b(), 150),
    );
}

// ---------------------------------------------------------------------------
// 功能栏按钮
// ---------------------------------------------------------------------------

/// 功能栏控件统一度量：所有操作按钮共用同一高度、圆角、图标尺寸、字重与内边距。
const ACT_R: u8 = 10;
const ACT_FONT: f32 = 11.5;
const ACT_ICON: f32 = 14.5;
const ACT_GAP: f32 = 5.5;

struct BtnSpec<'a> {
    id: egui::Id,
    label: Option<&'a str>,
    icon: Ic,
    active: bool,
    success: bool,
    danger: bool,
}

#[allow(clippy::too_many_arguments)]
fn draw_act_btn(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    pal: &CP,
    rect: Rect,
    spec: BtnSpec<'_>,
) -> bool {
    let resp = ui.interact(rect, spec.id, Sense::click());
    let ht = ui
        .ctx()
        .animate_bool_with_time(spec.id.with("h"), resp.hovered(), 0.16);
    let down = resp.is_pointer_button_down_on();
    let radius = egui::CornerRadius::same(ACT_R);
    // 统一状态色：常态无底、悬停淡紫胶囊 + 细描边、激活淡紫底 + 紫描边、成功绿、危险红。
    let (bg, border, fg) = if spec.success {
        (
            pal.ok_soft,
            Some(Stroke::new(1.0, c_alpha(pal.ok, 0.30))),
            pal.ok,
        )
    } else if spec.active {
        let fill = if down {
            c_alpha(pal.a, 0.24)
        } else if ht > 0.01 {
            lerp(pal.a_soft, c_alpha(pal.a, 0.18), ht * 0.45)
        } else {
            pal.a_soft
        };
        (
            fill,
            Some(Stroke::new(
                1.0,
                c_alpha(pal.a, 0.30 + if ht > 0.01 { 0.08 } else { 0.0 }),
            )),
            pal.a,
        )
    } else if ht > 0.001 || down {
        let hover_bg = if spec.danger {
            pal.danger_soft
        } else {
            pal.hover
        };
        let fill = lerp(
            Color32::TRANSPARENT,
            hover_bg,
            if down { ht.max(0.75) } else { ht },
        );
        let stroke_col = if spec.danger { pal.danger } else { pal.line };
        let border = Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(
                stroke_col.r(),
                stroke_col.g(),
                stroke_col.b(),
                (stroke_col.a() as f32 * ht) as u8,
            ),
        );
        let fg = if spec.danger {
            lerp(pal.soft, pal.danger, ht)
        } else {
            lerp(pal.soft, pal.ink, ht)
        };
        (fill, Some(border), fg)
    } else {
        (Color32::TRANSPARENT, None, pal.soft)
    };
    // 按下时再收一点亮度，给点击一个即时反馈。
    let bg = if down && !spec.success && !spec.active {
        lerp(bg, pal.hover, 0.35)
    } else {
        bg
    };
    if bg != Color32::TRANSPARENT || border.is_some() {
        p.rect_filled(rect, radius, bg);
        if let Some(stroke) = border {
            if stroke.width > 0.0 && stroke.color.a() > 0 {
                p.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            }
        }
    }
    if let Some(label) = spec.label {
        let font = bold(ACT_FONT);
        let tw = text_w(p, label, font.clone());
        let total = ACT_ICON + ACT_GAP + tw;
        let start = rect.center().x - total * 0.5;
        let icon_rect = Rect::from_center_size(
            Pos2::new(start + ACT_ICON * 0.5, rect.center().y),
            Vec2::splat(ACT_ICON),
        );
        paint_ic(p, icon_rect, spec.icon, fg);
        p.text(
            Pos2::new(start + ACT_ICON + ACT_GAP, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    } else {
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ACT_ICON));
        paint_ic(p, icon_rect, spec.icon, fg);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn c_alpha(col: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (255.0 * a.clamp(0.0, 1.0)) as u8)
}

/// 在现有 alpha 上乘一个系数（`line` / `line_strong` 这类本身带透明度的颜色用，
/// 不要拿 `c_alpha` 当它用——那样会把原本 10% 的细线变成 90% 的深色线）。
fn with_alpha(col: Color32, k: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        col.r(),
        col.g(),
        col.b(),
        (col.a() as f32 * k.clamp(0.0, 1.0)) as u8,
    )
}

/// 代码块功能栏/最小控制簇的输出，供渲染态与编辑态共同消费。
pub struct CodeBarOut {
    pub copied: bool,
    pub new_lang: Option<String>,
    pub fold_clicked: bool,
    pub delete_clicked: bool,
    pub header_rect: Rect,
    pub header_clicked: bool,
}

impl Default for CodeBarOut {
    fn default() -> Self {
        Self {
            copied: false,
            new_lang: None,
            fold_clicked: false,
            delete_clicked: false,
            header_rect: Rect::NOTHING,
            header_clicked: false,
        }
    }
}

pub fn code_bar_height(ctx: &egui::Context) -> f32 {
    if code_prefs(ctx).show_toolbar {
        44.0
    } else {
        34.0
    }
}

/// 画独立代码块收起功能栏后的最小控制簇（右上角折叠 + 设置）。
///
/// 功能栏开启时，独立代码块不再占用顶部 44px：复制 / 删除 / 折叠 / 设置四个按钮
/// 已收进代码第一行右上角的悬浮盒，由 [`code_block_overlay`] 在代码正文之后绘制；
/// 这里只在 `show_toolbar == false` 时占位 34px 并绘制最小控制簇。
#[allow(clippy::too_many_arguments)]
pub fn code_bar(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    lang: &str,
    _code: &str,
    folded: bool,
    actions: &mut Vec<Action>,
) -> CodeBarOut {
    let ctx = ui.ctx().clone();
    let prefs = code_prefs(&ctx);
    let mut out = CodeBarOut::default();
    if prefs.show_toolbar {
        return out;
    }
    let dark = theme.kind.is_dark();
    let cp = pal(dark);
    let meta = lang_meta(lang);
    let line_count = _code.lines().count().max(1);
    let w = ui.available_width();
    let mut st = pop_state(&ctx);

    // ---------- 收起功能栏后的最小控制簇：右侧 8px，顶部 4px ----------
    let (full, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let p = ui.painter().clone();
    let cluster = Rect::from_min_size(
        Pos2::new(full.right() - 8.0 - 182.0, full.top() + 4.0),
        Vec2::new(182.0, 28.0),
    );
    out.header_rect = full;
    // 背后一层柔和渐变遮罩，让图标在代码上仍可读。
    p.rect_filled(
        Rect::from_min_max(
            Pos2::new(full.left(), full.top()),
            Pos2::new(full.right(), full.bottom()),
        ),
        0.0,
        with_alpha(theme.code_bg_top, 0.72),
    );
    p.circle_filled(
        Pos2::new(cluster.left() + 7.0, cluster.center().y),
        3.0,
        cp.a,
    );
    p.circle_stroke(
        Pos2::new(cluster.left() + 7.0, cluster.center().y),
        5.0,
        Stroke::new(1.5, cp.a_soft),
    );
    let mini = format!("{} · {} 行", meta.name, line_count);
    p.text(
        Pos2::new(cluster.left() + 17.0, cluster.center().y),
        Align2::LEFT_CENTER,
        &mini,
        bold(10.5),
        cp.muted,
    );
    let fold_rect = Rect::from_min_size(
        Pos2::new(cluster.right() - 28.0 - 66.0, cluster.top()),
        Vec2::new(66.0, 26.0),
    );
    if draw_act_btn(
        ui,
        &p,
        &cp,
        fold_rect,
        BtnSpec {
            id: ui.make_persistent_id(("cb", idx, "mini_fold")),
            label: Some(if folded { "展开" } else { "折叠" }),
            icon: Ic::Fold,
            active: false,
            success: false,
            danger: false,
        },
    ) {
        out.fold_clicked = true;
        out.header_clicked = true;
        actions.push(Action::FoldToggle(idx));
    }
    let set_rect = Rect::from_min_size(
        Pos2::new(cluster.right() - 28.0, cluster.top()),
        Vec2::splat(26.0),
    );
    if draw_act_btn(
        ui,
        &p,
        &cp,
        set_rect,
        BtnSpec {
            id: ui.make_persistent_id(("cb", idx, "mini_set")),
            label: None,
            icon: Ic::Gear,
            active: st.set_for == Some(idx),
            success: false,
            danger: false,
        },
    ) {
        out.header_clicked = true;
        if st.set_for == Some(idx) {
            close_set(&mut st);
        } else {
            close_lang(&mut st);
            st.set_for = Some(idx);
            st.set_anchor = set_rect;
            st.set_open_at = Some(ui.input(|i| i.time));
        }
        st.lang_anchor = Rect::NOTHING;
    }
    if st.set_for == Some(idx) {
        st.set_anchor = set_rect;
    }
    hover_tip(ui, set_rect, "代码块设置");
    save_pop(&ctx, &st);
    out
}

// ---------------------------------------------------------------------------
// 浮层：设置 / 语言搜索
// ---------------------------------------------------------------------------

/// 代码组顶栏绘制结果：与 [`CodeBarOut`] 同口径，另带分组切换 / 右键菜单的增删标签。
pub struct CodeGroupBarOut {
    pub copied: bool,
    pub new_lang: Option<String>,
    pub fold_clicked: bool,
    pub delete_clicked: bool,
    pub header_rect: Rect,
    pub header_clicked: bool,
    pub switch_tab: Option<usize>,
    pub add_tab: bool,
    pub remove_tab: bool,
}

impl Default for CodeGroupBarOut {
    fn default() -> Self {
        Self {
            copied: false,
            new_lang: None,
            fold_clicked: false,
            delete_clicked: false,
            header_rect: Rect::NOTHING,
            header_clicked: false,
            switch_tab: None,
            add_tab: false,
            remove_tab: false,
        }
    }
}

// ---------------------------------------------------------------------------
// 独立代码块：第一行右上角操作悬浮盒 + 语言按钮
// ---------------------------------------------------------------------------

/// 独立代码块悬浮控件（复制/删除/折叠/设置操作盒 + 语言按钮）当前帧的几何与可见性。
/// 供渲染态/编辑态在正文命中之前判断是否需要避让。
#[derive(Clone, Copy, Debug)]
pub struct CodeFloatProbe {
    pub act_rect: Rect,
    pub act_visible: bool,
    pub lang_rect: Rect,
    pub lang_visible: bool,
    pub header_rect: Rect,
}

impl Default for CodeFloatProbe {
    fn default() -> Self {
        Self {
            act_rect: Rect::NOTHING,
            act_visible: false,
            lang_rect: Rect::NOTHING,
            lang_visible: false,
            header_rect: Rect::NOTHING,
        }
    }
}

/// 独立代码块悬浮操作盒 / 语言按钮的输出。
pub struct CodeOverlayOut {
    pub copied: bool,
    pub new_lang: Option<String>,
    pub fold_clicked: bool,
    pub delete_clicked: bool,
    pub header_rect: Rect,
    pub header_clicked: bool,
    pub lang_rect: Rect,
    pub lang_visible: bool,
    pub act_rect: Rect,
    pub act_visible: bool,
    /// 代码组：语言浮层顶部点分组芯片切组。
    pub switch_tab: Option<usize>,
    /// 代码组：右键语言按钮选择「增加一组」。
    pub add_tab: bool,
    /// 代码组：右键语言按钮选择「删除当前组」。
    pub remove_tab: bool,
}

impl Default for CodeOverlayOut {
    fn default() -> Self {
        Self {
            copied: false,
            new_lang: None,
            fold_clicked: false,
            delete_clicked: false,
            header_rect: Rect::NOTHING,
            header_clicked: false,
            lang_rect: Rect::NOTHING,
            lang_visible: false,
            act_rect: Rect::NOTHING,
            act_visible: false,
            switch_tab: None,
            add_tab: false,
            remove_tab: false,
        }
    }
}

/// 语言按钮高度：紧凑为 28px，与操作盒同高，单行 / 两行并排时严格齐平。
const CORNER_LANG_H: f32 = 28.0;
/// 操作悬浮盒内按钮高度：比标题栏按钮再矮一档，盒内上下各留 2px 呼吸。
const FLOAT_ACT_H: f32 = 24.0;
/// 操作悬浮盒内按钮左右内边距（比网页 7px 更紧凑，让四个按钮收成一条短胶囊）。
const FLOAT_ACT_PAD: f32 = 5.0;
/// 操作盒左右内边距。
const FLOAT_ACT_PAD_X: f32 = 3.0;
/// 删除按钮与折叠按钮之间留给分隔线的间距（含分隔线 1px）。
const FLOAT_SEP_GAP: f32 = 4.0;
/// 设置齿轮固定宽度。
const FLOAT_SET_W: f32 = 26.0;
/// 语言按钮与操作盒之间的横向间距。
const FLOAT_LANG_GAP: f32 = 5.0;
/// 代码正文不超过三行时，语言按钮与右上角操作盒并排在同一行；
/// 超过三行（四行及以上）才平滑转移到正文最后一行右下角。
const SHORT_CODE_MAX_LINES: usize = 3;

#[derive(Clone, Copy)]
struct CodeFloatGeom {
    act_box: Rect,
    copy_r: Rect,
    del_r: Rect,
    fold_r: Rect,
    set_r: Rect,
    sep_x: f32,
    lang_rect: Rect,
    act_hot: Rect,
    lang_hot: Rect,
    short: bool,
    folded: bool,
    show_toolbar: bool,
}

fn corner_lang_size(p: &egui::Painter, lang: &str) -> Vec2 {
    let meta = lang_meta(lang);
    // 网页 `.cb-lang-btn.cb-lang-float`：padding 0 10px 0 5px；图标 22 + gap7 + 名称 + gap7 + 箭头13。
    let name_w = text_w(p, &meta.name, bold(11.5)).min(120.0);
    Vec2::new(5.0 + 22.0 + 7.0 + name_w + 7.0 + 13.0 + 10.0, CORNER_LANG_H)
}

/// 代码组的常驻区分标记：贴外壳内侧左边的一条细圆角强调轨。
/// 不占布局、不压正文；浅/深色都与主题强调色同源，悬停/编辑/折叠态都稳定可见，
/// 让用户不必右键语言按钮就能一眼分出代码组与独立代码块。
pub fn paint_code_group_marker(ui: &egui::Ui, theme: &Theme, shell_rect: Rect) {
    if shell_rect.width() < 40.0 || shell_rect.height() < 34.0 {
        return;
    }
    let cp = pal(theme.kind.is_dark());
    let inset = (shell_rect.height() * 0.5 - 14.0).max(8.0);
    let rail = Rect::from_min_max(
        Pos2::new(shell_rect.left() + 1.5, shell_rect.top() + inset),
        Pos2::new(shell_rect.left() + 4.0, shell_rect.bottom() - inset),
    );
    let alpha: f32 = if cp.dark { 0.78 } else { 0.58 };
    ui.painter().rect_filled(
        rail,
        egui::CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(
            cp.a.r(),
            cp.a.g(),
            cp.a.b(),
            (255.0 * alpha).round() as u8,
        ),
    );
}

/// 计算悬浮操作盒、语言按钮（短代码行内 / 右下角两种落点）与热区。
///
/// - 操作盒贴齐内层编辑区（代码卡）的顶边与右边框（外壳内缩 `CODE_SHELL_PAD`），
///   4 个按钮更紧凑、更矮，收进一条贴边的圆角胶囊；
/// - 语言按钮默认贴齐内层编辑区（代码卡）的右边框与底边框，右下角与编辑框重合；
/// - 一至三行代码（`lines <= SHORT_CODE_MAX_LINES`）时语言按钮都移到操作盒
///   左侧同一行，和单行逻辑完全一致；超过三行才平滑下移；
/// - 多个语言落点之间用 260ms 补间过渡，行数变化时语言按钮平滑下滑，操作盒保持不动。
fn code_float_geom(
    ui: &egui::Ui,
    p: &egui::Painter,
    idx: usize,
    lang: &str,
    code: &str,
    folded: bool,
    editable_lang: bool,
    shell_rect: Rect,
) -> CodeFloatGeom {
    let prefs = code_prefs(ui.ctx());
    let show_toolbar = prefs.show_toolbar;
    let lines = code.lines().count().max(1);
    let short = editable_lang && show_toolbar && !folded && lines <= SHORT_CODE_MAX_LINES;

    let copy_w =
        G_ACT_ICON + G_ACT_GAP + text_w(p, "已复制", bold(G_ACT_FONT)) + FLOAT_ACT_PAD * 2.0;
    let del_w = G_ACT_ICON + G_ACT_GAP + text_w(p, "删除", bold(G_ACT_FONT)) + FLOAT_ACT_PAD * 2.0;
    let fold_w = G_ACT_ICON + G_ACT_GAP + text_w(p, "折叠", bold(G_ACT_FONT)) + FLOAT_ACT_PAD * 2.0;
    // 盒内左右各 3；按钮间隔 1，分隔线占 1 + 两侧各 2。
    let inner_w = copy_w + 1.0 + del_w + 1.0 + FLOAT_SEP_GAP + 1.0 + fold_w + 1.0 + FLOAT_SET_W;
    let act_w = inner_w + FLOAT_ACT_PAD_X * 2.0;
    // 内层编辑区（代码卡）的边框：外壳四周内缩 CODE_SHELL_PAD。
    // 操作盒顶边、右边都直接贴齐这条内边框，不再悬空在外壳里。
    let inner_right = shell_rect.right() - CODE_SHELL_PAD;
    let inner_top = shell_rect.top() + CODE_SHELL_PAD;
    let act_box = Rect::from_min_size(
        Pos2::new(inner_right - act_w, inner_top),
        Vec2::new(act_w, CORNER_LANG_H),
    );
    let btn_y = act_box.top() + (CORNER_LANG_H - FLOAT_ACT_H) * 0.5;
    let mut x = act_box.left() + FLOAT_ACT_PAD_X;
    let copy_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(copy_w, FLOAT_ACT_H));
    x = copy_r.right() + 1.0;
    let del_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(del_w, FLOAT_ACT_H));
    x = del_r.right() + 1.0;
    let sep_x = x + FLOAT_SEP_GAP * 0.5;
    x += FLOAT_SEP_GAP + 1.0;
    let fold_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(fold_w, FLOAT_ACT_H));
    x = fold_r.right() + 1.0;
    let set_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(FLOAT_SET_W, FLOAT_ACT_H));

    let lang_size = corner_lang_size(p, lang);
    // 一至三行：语言按钮贴在操作盒左侧同一行，顶边与操作盒一致。
    let short_rect = Rect::from_min_size(
        Pos2::new(act_box.left() - FLOAT_LANG_GAP - lang_size.x, act_box.top()),
        lang_size,
    );
    // 内层编辑区（代码卡）的底边框：语言按钮右下角直接与这条内边框重合。
    let inner_bottom = shell_rect.bottom() - CODE_SHELL_PAD;
    let min_top = inner_top;
    // 多行（>3 行）：语言按钮贴齐内层编辑区的右边框与底边框，与编辑框右下角重合。
    let normal_rect = Rect::from_min_size(
        Pos2::new(
            inner_right - lang_size.x,
            (inner_bottom - CORNER_LANG_H).max(min_top),
        ),
        lang_size,
    );
    let short_t = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(("cb", idx, "lang_short_anim")),
        short,
        0.26,
    );
    let lang_rect = Rect::from_min_size(
        Pos2::new(
            short_rect.left() + (normal_rect.left() - short_rect.left()) * (1.0 - short_t),
            short_rect.top() + (normal_rect.top() - short_rect.top()) * (1.0 - short_t),
        ),
        lang_size,
    );

    // 操作盒热区：右上角一块略大的区域；短代码时把同一行的语言按钮也算进来，
    // 这样鼠标移到操作盒或语言按钮都会同时浮现两者。
    let pad_x = if short { 18.0 } else { 26.0 };
    let extra = if short {
        FLOAT_LANG_GAP + lang_size.x
    } else {
        0.0
    };
    let act_hot = Rect::from_min_max(
        Pos2::new(
            act_box.left() - extra - pad_x,
            (shell_rect.top() - 2.0).max(act_box.top() - 14.0),
        ),
        Pos2::new(
            shell_rect.right() + 4.0,
            (act_box.bottom() + 14.0).min(shell_rect.bottom() + 4.0),
        ),
    );
    let lang_hot = if short {
        short_rect.expand2(Vec2::new(18.0, 14.0))
    } else {
        // 非短代码：贴着盒子右下角的语言按钮热区（与原实现一致）。
        Rect::from_min_max(
            Pos2::new(
                (normal_rect.left() - 28.0).max(shell_rect.left()),
                (normal_rect.top() - 16.0).max(shell_rect.top()),
            ),
            Pos2::new(shell_rect.right(), shell_rect.bottom()),
        )
    };

    CodeFloatGeom {
        act_box,
        copy_r,
        del_r,
        fold_r,
        set_r,
        sep_x,
        lang_rect,
        act_hot,
        lang_hot,
        short,
        folded,
        show_toolbar,
    }
}

fn code_float_visibility(
    ctx: &egui::Context,
    idx: usize,
    g: &CodeFloatGeom,
    editable_lang: bool,
    engaged: bool,
) -> (bool, bool) {
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let in_act = pointer.is_some_and(|p| g.act_hot.contains(p));
    // 折叠态与参考网页一致：悬停第一行右上角仍可呼出操作盒（复制 / 删除 / 展开 / 设置），
    // 但语言按钮始终隐藏（折叠态没有可切换语言的代码正文）。
    if g.folded {
        return (g.show_toolbar && in_act, false);
    }
    let lang_open = editable_lang && pop_state(ctx).lang_for == Some(idx);
    let in_lang = pointer.is_some_and(|p| g.lang_hot.contains(p));
    // 点击进入代码编辑区域后（`engaged`）语言按钮保持显示，不再要求鼠标停在右下角；
    // 三行内（操作盒与语言按钮同排）的代码块 / 代码组：鼠标停在操作盒或语言按钮
    // 任一热区都会一起露出；超过三行时语言按钮在右下角，悬停右下角或进入编辑态露出。
    // 代码组与独立代码块共用这套可见性逻辑。
    let (act_show, lang_show) = if g.short {
        let both = in_act || in_lang || lang_open || engaged;
        (g.show_toolbar && both, both)
    } else {
        (
            g.show_toolbar && in_act,
            editable_lang && (in_lang || lang_open || engaged),
        )
    };
    (act_show, lang_show)
}

/// 只探测当前帧悬浮操作盒 / 语言按钮的几何与可见性（不交互、不绘制）。
pub fn code_float_probe(
    ui: &egui::Ui,
    idx: usize,
    lang: &str,
    code: &str,
    folded: bool,
    shell_rect: Rect,
    editable_lang: bool,
    engaged: bool,
) -> CodeFloatProbe {
    if shell_rect.width() < 40.0 || shell_rect.height() < 30.0 {
        return CodeFloatProbe::default();
    }
    let p = ui.painter().clone();
    let g = code_float_geom(ui, &p, idx, lang, code, folded, editable_lang, shell_rect);
    let (act_visible, lang_visible) =
        code_float_visibility(ui.ctx(), idx, &g, editable_lang, engaged);
    let mut header_rect = Rect::NOTHING;
    if act_visible {
        header_rect = header_rect.union(g.act_box);
    }
    if lang_visible {
        header_rect = header_rect.union(g.lang_rect);
    }
    CodeFloatProbe {
        act_rect: g.act_box,
        act_visible,
        lang_rect: g.lang_rect,
        lang_visible,
        header_rect,
    }
}

/// 绘制独立代码块的悬浮操作盒（第一行右上角）与语言按钮，并驱动设置 / 语言浮层。
///
/// - 四个操作按钮默认隐藏；鼠标进入代码盒子右上角热区时才整体浮现；
/// - 语言按钮默认隐藏；非短代码时在鼠标进入盒子右下角，或点击进入代码编辑区域后浮现；
/// - 单行、两行、三行代码时操作盒与语言按钮并成同一行，鼠标移到这行的任一位置或进入编辑态会一起浮现；
/// - 代码增加到超过三行（四行及以上）时，语言按钮才从同一行平滑转移到正文最后一行右下角，操作盒保持贴齐右上内边框；
/// - 折叠态 / 收起功能栏（`show_toolbar=false`）时操作盒始终隐藏。
#[allow(clippy::too_many_arguments)]
pub fn code_block_overlay(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    lang: &str,
    code: &str,
    folded: bool,
    shell_rect: Rect,
    editable_lang: bool,
    engaged: bool,
    actions: &mut Vec<Action>,
) -> CodeOverlayOut {
    code_overlay_impl(
        ui,
        theme,
        idx,
        lang,
        code,
        folded,
        shell_rect,
        editable_lang,
        engaged,
        None,
        actions,
    )
}

/// 代码组悬浮层：右上角操作盒 + 右下角语言/分组按钮，交互与 [`code_block_overlay`] 一致；
/// 额外支持语言浮层顶部的分组芯片切换与右键增删分组。一至三行时语言按钮与操作盒
/// 同排（在操作盒左侧），超过三行自动平滑转移到右下角，行为与代码块完全一致。
#[allow(clippy::too_many_arguments)]
pub fn code_group_overlay(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    items: &[CodeGroupItem],
    active: usize,
    code: &str,
    folded: bool,
    shell_rect: Rect,
    editable_lang: bool,
    engaged: bool,
    actions: &mut Vec<Action>,
) -> CodeOverlayOut {
    let active = active.min(items.len().saturating_sub(1));
    let (lang, code) = items
        .get(active)
        .map(|it| (it.lang.as_str(), it.code.as_str()))
        .unwrap_or(("", code));
    code_overlay_impl(
        ui,
        theme,
        idx,
        lang,
        code,
        folded,
        shell_rect,
        editable_lang,
        engaged,
        Some((items, active)),
        actions,
    )
}

/// 公式块悬浮操作盒几何：与代码块同款胶囊，额外多一个「编辑」按钮，
/// 右下角不再有语言按钮。
struct FormulaFloatGeom {
    act_box: Rect,
    edit_r: Rect,
    copy_r: Rect,
    del_r: Rect,
    sep_x: f32,
    fold_r: Rect,
    set_r: Rect,
    act_hot: Rect,
}

fn formula_float_geom(p: &egui::Painter, shell_rect: Rect) -> FormulaFloatGeom {
    let edit_w = G_ACT_ICON + G_ACT_GAP + text_w(p, "编辑", bold(G_ACT_FONT)) + FLOAT_ACT_PAD * 2.0;
    let copy_w = G_ACT_ICON + G_ACT_GAP + text_w(p, "复制", bold(G_ACT_FONT)) + FLOAT_ACT_PAD * 2.0;
    let del_w = G_ACT_ICON + G_ACT_GAP + text_w(p, "删除", bold(G_ACT_FONT)) + FLOAT_ACT_PAD * 2.0;
    let fold_w = G_ACT_ICON + G_ACT_GAP + text_w(p, "折叠", bold(G_ACT_FONT)) + FLOAT_ACT_PAD * 2.0;
    let inner_w = edit_w
        + 1.0
        + copy_w
        + 1.0
        + del_w
        + 1.0
        + FLOAT_SEP_GAP
        + 1.0
        + fold_w
        + 1.0
        + FLOAT_SET_W;
    let act_w = inner_w + FLOAT_ACT_PAD_X * 2.0;
    let inner_right = shell_rect.right() - CODE_SHELL_PAD;
    let inner_top = shell_rect.top() + CODE_SHELL_PAD;
    let act_box = Rect::from_min_size(
        Pos2::new(inner_right - act_w, inner_top),
        Vec2::new(act_w, CORNER_LANG_H),
    );
    let btn_y = act_box.top() + (CORNER_LANG_H - FLOAT_ACT_H) * 0.5;
    let mut x = act_box.left() + FLOAT_ACT_PAD_X;
    let edit_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(edit_w, FLOAT_ACT_H));
    x = edit_r.right() + 1.0;
    let copy_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(copy_w, FLOAT_ACT_H));
    x = copy_r.right() + 1.0;
    let del_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(del_w, FLOAT_ACT_H));
    x = del_r.right() + 1.0;
    let sep_x = x + FLOAT_SEP_GAP * 0.5;
    x += FLOAT_SEP_GAP + 1.0;
    let fold_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(fold_w, FLOAT_ACT_H));
    x = fold_r.right() + 1.0;
    let set_r = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(FLOAT_SET_W, FLOAT_ACT_H));
    let act_hot = Rect::from_min_max(
        Pos2::new(
            (act_box.left() - 26.0).max(shell_rect.left() - 4.0),
            (shell_rect.top() - 2.0).max(act_box.top() - 14.0),
        ),
        Pos2::new(
            shell_rect.right() + 4.0,
            (act_box.bottom() + 14.0).min(shell_rect.bottom() + 4.0),
        ),
    );
    FormulaFloatGeom {
        act_box,
        edit_r,
        copy_r,
        del_r,
        sep_x,
        fold_r,
        set_r,
        act_hot,
    }
}

/// 当前处于「点击选中」状态的公式块下标（由编辑器每帧写入 `ctx` 临时数据）。
/// 公式块不可直接编辑源码，点击它只会选中并展示右上角快捷操作盒；
/// 这里用上下文临时状态把选中块下标传给渲染层，避免改动 `RenderEnv` 的全部构造点。
const FORMULA_PINNED_ID: &str = "markd_formula_pinned_block";

/// 设置当前被点击选中的公式块；`None` 表示没有选中的公式块。
pub fn set_formula_pinned(ctx: &egui::Context, idx: Option<usize>) {
    let value = idx.unwrap_or(usize::MAX);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(FORMULA_PINNED_ID), value));
}

/// 读取当前被点击选中的公式块下标。
pub fn formula_pinned(ctx: &egui::Context) -> Option<usize> {
    ctx.data(|d| {
        d.get_temp::<usize>(egui::Id::unique(FORMULA_PINNED_ID))
            .filter(|&v| v != usize::MAX)
    })
}

/// 块级数学 / 化学公式的右上角悬浮操作盒：编辑 / 复制 / 删除 / 折叠 / 设置。
/// 公式没有语言属性，因此不渲染右下角语言按钮；设置弹层保留「显示编号」开关与自定义编号输入。
#[allow(clippy::too_many_arguments)]
pub fn formula_block_overlay(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    latex: &str,
    folded: bool,
    number: Option<&str>,
    shell_rect: Rect,
    actions: &mut Vec<Action>,
) {
    let numbered = number.is_some();
    let ctx = ui.ctx().clone();
    if shell_rect.width() < 40.0 || shell_rect.height() < 30.0 {
        return;
    }
    let dark = theme.kind.is_dark();
    let cp = pal(dark);
    let now = ctx.input(|i| i.time);
    let mut st = pop_state(&ctx);
    let painter = ui.painter().clone();
    let geom = formula_float_geom(&painter, shell_rect);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let in_act = pointer.is_some_and(|p| geom.act_hot.contains(p));
    let set_open = st.set_for == Some(idx);
    // 悬浮热区、设置浮层打开、或该公式块处于「点击选中」状态时都显示操作盒。
    // 点击后选中态保持在本块上，直到用户点击其它块或空白处。
    let pinned = formula_pinned(&ctx) == Some(idx);
    let act_show = in_act || set_open || pinned;
    trace_act_box(geom.act_box, act_show);
    let act_reveal = ctx.animate_bool_with_time(
        ui.make_persistent_id(("fb", idx, "act_float_r")),
        act_show,
        0.18,
    );
    let copy_done = st.copy_until.get(&idx).is_some_and(|t| *t > now);
    if copy_done {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
    let mut header_clicked = false;

    if act_show || act_reveal > 0.01 {
        let dy = (1.0 - act_reveal) * -5.0;
        let act_draw = geom.act_box.translate(Vec2::new(0.0, dy));
        let mut pf = painter.clone();
        pf.multiply_opacity(act_reveal);
        let radius = egui::CornerRadius::same(10);
        pf.add(
            egui::epaint::Shadow {
                offset: [0, 5],
                blur: 14,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 130)
                } else {
                    Color32::from_rgba_unmultiplied(28, 40, 90, 42)
                },
            }
            .as_shape(act_draw, 10.0),
        );
        pf.rect_filled(act_draw, radius, with_alpha(cp.card, 0.94));
        pf.rect_stroke(
            act_draw,
            radius,
            Stroke::new(1.0, lerp(cp.line, c_alpha(cp.a, 0.24), 0.55)),
            StrokeKind::Inside,
        );
        let hl = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 148)
        };
        pf.line_segment(
            [
                Pos2::new(act_draw.left() + 10.0, act_draw.top() + 1.0),
                Pos2::new(act_draw.right() - 10.0, act_draw.top() + 1.0),
            ],
            Stroke::new(1.0, hl),
        );
        let sep_dx = act_draw.left() - geom.act_box.left();
        let sep_y = act_draw.center().y;
        pf.line_segment(
            [
                Pos2::new(geom.sep_x + sep_dx, sep_y - 8.0),
                Pos2::new(geom.sep_x + sep_dx, sep_y + 8.0),
            ],
            Stroke::new(1.0, with_alpha(cp.line_strong, 0.62)),
        );
        let draw_rect = |r: Rect| r.translate(Vec2::new(0.0, dy));
        let fold_label = if folded { "展开" } else { "折叠" };
        let copy_label = if copy_done { "已复制" } else { "复制" };

        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.edit_r,
            draw_rect(geom.edit_r),
            ui.make_persistent_id(("fb", idx, "edit")),
            Some("编辑"),
            Ic::Edit,
            false,
            false,
            false,
        ) {
            header_clicked = true;
            actions.push(Action::EditFormula(idx));
        }
        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.copy_r,
            draw_rect(geom.copy_r),
            ui.make_persistent_id(("fb", idx, "copy")),
            Some(copy_label),
            if copy_done { Ic::Check } else { Ic::Copy },
            copy_done,
            false,
            false,
        ) {
            header_clicked = true;
            if latex.trim().is_empty() {
                actions.push(Action::Notify("公式是空的".to_string()));
            } else {
                ctx.copy_text(latex.to_string());
                st.copy_until.insert(idx, now + 1.45);
                actions.push(Action::Notify("复制成功".to_string()));
                ctx.request_repaint_after(std::time::Duration::from_millis(1500));
            }
        }
        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.del_r,
            draw_rect(geom.del_r),
            ui.make_persistent_id(("fb", idx, "del")),
            Some("删除"),
            Ic::Trash,
            false,
            true,
            false,
        ) {
            header_clicked = true;
            actions.push(Action::AskDeleteBlock(idx));
        }
        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.fold_r,
            draw_rect(geom.fold_r),
            ui.make_persistent_id(("fb", idx, "fold")),
            Some(fold_label),
            Ic::Fold,
            false,
            false,
            false,
        ) {
            header_clicked = true;
            actions.push(Action::FoldToggle(idx));
        }
        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.set_r,
            draw_rect(geom.set_r),
            ui.make_persistent_id(("fb", idx, "set")),
            None,
            Ic::Gear,
            false,
            false,
            st.set_for == Some(idx),
        ) {
            header_clicked = true;
            if st.set_for == Some(idx) {
                formula_number_commit(&mut st, idx, numbered, actions);
                close_set(&mut st);
            } else {
                close_lang(&mut st);
                st.set_for = Some(idx);
                st.set_anchor = geom.set_r;
                st.set_open_at = Some(now);
                st.formula_num_for = Some(idx);
                st.formula_num_text = normalize_formula_number(number.unwrap_or("1"));
                st.formula_num_committed = st.formula_num_text.clone();
                st.formula_num_focus = false;
            }
        }
        if act_show {
            hover_tip(ui, geom.edit_r, "打开公式工作室编辑当前公式");
            hover_tip(ui, geom.copy_r, "复制 LaTeX 源码");
            hover_tip(ui, geom.del_r, "删除公式块");
            hover_tip(
                ui,
                geom.fold_r,
                if folded {
                    "展开公式"
                } else {
                    "折叠公式"
                },
            );
            hover_tip(ui, geom.set_r, "公式设置");
        }
    } else if st.set_for == Some(idx) {
        st.set_anchor = geom.set_r;
    }

    if let Some(anchor) = (st.set_for == Some(idx)).then_some(st.set_anchor)
        && show_formula_set_popover(&ctx, theme, idx, folded, number, anchor, &mut st, actions)
    {
        close_set(&mut st);
    }
    let _ = header_clicked;
    save_pop(&ctx, &st);
}

fn normalize_formula_number(text: &str) -> String {
    let t = text.trim();
    if t.is_empty() {
        "1".to_string()
    } else {
        t.to_string()
    }
}

/// 把浮层里的编号草稿写入源码；内容没有变化时不发动作，也不产生额外撤销记录。
fn formula_number_commit(
    st: &mut CodePopState,
    idx: usize,
    numbered: bool,
    actions: &mut Vec<Action>,
) {
    if !numbered || st.formula_num_for != Some(idx) {
        return;
    }
    let next = normalize_formula_number(&st.formula_num_text);
    st.formula_num_text = next.clone();
    if st.formula_num_committed != next {
        st.formula_num_committed = next.clone();
        actions.push(Action::FormulaSetNumber(idx, Some(next)));
    }
}

/// 公式设置轻弹层：显示编号开关 + 自定义编号输入框，样式与代码设置浮层同源。
#[allow(clippy::too_many_arguments)]
fn show_formula_set_popover(
    ctx: &egui::Context,
    theme: &Theme,
    idx: usize,
    folded: bool,
    number: Option<&str>,
    anchor: Rect,
    st: &mut CodePopState,
    actions: &mut Vec<Action>,
) -> bool {
    let numbered = number.is_some();
    let cp = pal(theme.kind.is_dark());
    let screen = ctx.content_rect();
    const W: f32 = 264.0;
    const H: f32 = 202.0;
    let (pos, _) = pop_pos(anchor, W, H, true, screen);
    let mut close = false;
    let mut clicked_toggle = false;
    let mut commit_on_enter = false;
    let mut draft = st.formula_num_text.clone();
    let focus_pending = st.formula_num_focus && numbered;
    let mut input_resp: Option<egui::Response> = None;
    let area = egui::Area::new(egui::Id::unique("markd_formula_set_pop"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            pop_frame(&cp).show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(W, H), Sense::hover());
                let p = ui.painter().clone();
                let ox = rect.left();
                let oy = rect.top();
                p.text(
                    Pos2::new(ox + 16.0, oy + 20.0),
                    egui::Align2::LEFT_CENTER,
                    "公式设置",
                    bold(12.5),
                    cp.ink,
                );
                p.text(
                    Pos2::new(ox + 16.0, oy + 38.0),
                    egui::Align2::LEFT_CENTER,
                    if folded {
                        "公式当前已折叠"
                    } else {
                        "块级公式 · 无需语言设置"
                    },
                    prop(10.5),
                    cp.muted,
                );
                p.line_segment(
                    [
                        Pos2::new(ox + 14.0, oy + 54.0),
                        Pos2::new(ox + W - 14.0, oy + 54.0),
                    ],
                    Stroke::new(1.0, cp.line),
                );
                // 行 1：显示编号开关
                let row =
                    Rect::from_min_size(Pos2::new(ox + 12.0, oy + 62.0), Vec2::new(W - 24.0, 54.0));
                p.rect_filled(row, egui::CornerRadius::same(10), cp.surface);
                p.rect_stroke(
                    row,
                    egui::CornerRadius::same(10),
                    Stroke::new(1.0, cp.line),
                    StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(row.left() + 12.0, row.top() + 18.0),
                    egui::Align2::LEFT_CENTER,
                    "显示编号",
                    bold(11.5),
                    cp.ink,
                );
                p.text(
                    Pos2::new(row.left() + 12.0, row.top() + 36.0),
                    egui::Align2::LEFT_CENTER,
                    "在块最右侧居中显示编号",
                    prop(10.0),
                    cp.muted,
                );
                let sw_r = Rect::from_min_size(
                    Pos2::new(row.right() - 12.0 - 36.0, row.center().y - 10.5),
                    Vec2::new(36.0, 21.0),
                );
                let resp = cb_switch(
                    ctx,
                    ui,
                    &p,
                    &cp,
                    sw_r,
                    ui.make_persistent_id(("fb", idx, "num_switch")),
                    numbered,
                );
                clicked_toggle = resp.clicked();
                // 行 2：自定义编号内容
                let row2 = Rect::from_min_size(
                    Pos2::new(ox + 12.0, oy + 122.0),
                    Vec2::new(W - 24.0, 46.0),
                );
                p.rect_filled(row2, egui::CornerRadius::same(10), cp.surface);
                p.rect_stroke(
                    row2,
                    egui::CornerRadius::same(10),
                    Stroke::new(1.0, cp.line),
                    StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(row2.left() + 12.0, row2.center().y),
                    egui::Align2::LEFT_CENTER,
                    "编号内容",
                    bold(11.5),
                    if numbered { cp.ink } else { cp.muted },
                );
                let input_r = Rect::from_min_size(
                    Pos2::new(row2.right() - 10.0 - 118.0, row2.center().y - 15.0),
                    Vec2::new(118.0, 30.0),
                );
                p.rect_filled(
                    input_r,
                    egui::CornerRadius::same(8),
                    if numbered { cp.pill } else { cp.surface },
                );
                p.rect_stroke(
                    input_r,
                    egui::CornerRadius::same(8),
                    Stroke::new(1.0, if numbered { cp.pill_line } else { cp.line }),
                    StrokeKind::Inside,
                );
                if numbered {
                    let resp = ui.put(
                        input_r,
                        egui::TextEdit::singleline(&mut draft)
                            .id(ui.make_persistent_id(("fb", idx, "num_input")))
                            .frame(egui::Frame::NONE)
                            .desired_width(118.0)
                            .margin(egui::Margin::symmetric(9, 5))
                            .font(FontId::proportional(11.5))
                            .text_color(cp.ink)
                            .hint_text(
                                egui::RichText::new("1")
                                    .color(cp.muted)
                                    .font(FontId::proportional(11.5)),
                            ),
                    );
                    commit_on_enter =
                        resp.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
                    input_resp = Some(resp);
                } else {
                    p.text(
                        Pos2::new(input_r.left() + 9.0, input_r.center().y),
                        egui::Align2::LEFT_CENTER,
                        normalize_formula_number(&draft),
                        FontId::proportional(11.5),
                        cp.muted,
                    );
                }
                p.text(
                    Pos2::new(ox + 16.0, oy + 184.0),
                    egui::Align2::LEFT_CENTER,
                    "回车保存 · 编号自动写入公式源码",
                    prop(10.0),
                    cp.muted,
                );
            });
        });
    if st.formula_num_for == Some(idx) {
        st.formula_num_text = draft;
    }
    if focus_pending && let Some(resp) = input_resp.as_ref() {
        resp.request_focus();
        if resp.has_focus() {
            st.formula_num_focus = false;
        } else {
            ctx.request_repaint();
        }
    }
    if clicked_toggle {
        if numbered {
            actions.push(Action::FormulaSetNumber(idx, None));
            st.formula_num_committed.clear();
        } else {
            let next = normalize_formula_number(&st.formula_num_text);
            st.formula_num_text = next.clone();
            st.formula_num_committed = next.clone();
            st.formula_num_focus = true;
            actions.push(Action::FormulaSetNumber(idx, Some(next)));
        }
    } else if commit_on_enter {
        formula_number_commit(st, idx, numbered, actions);
        close = true;
    }
    if outside_click(ctx, area.response.rect, anchor) {
        formula_number_commit(st, idx, numbered, actions);
        close = true;
    }
    close
}

#[allow(clippy::too_many_arguments)]
fn code_overlay_impl(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    lang: &str,
    code: &str,
    folded: bool,
    shell_rect: Rect,
    editable_lang: bool,
    engaged: bool,
    group: Option<(&[CodeGroupItem], usize)>,
    actions: &mut Vec<Action>,
) -> CodeOverlayOut {
    let is_group = group.is_some();
    let active = group.map(|(_, a)| a).unwrap_or(0);
    let ctx = ui.ctx().clone();
    let prefs = code_prefs(&ctx);
    let mut out = CodeOverlayOut::default();
    if shell_rect.width() < 40.0 || shell_rect.height() < 30.0 {
        return out;
    }
    let dark = theme.kind.is_dark();
    let cp = pal(dark);
    let meta = lang_meta(lang);
    let now = ctx.input(|i| i.time);
    let mut st = pop_state(&ctx);
    let painter = ui.painter().clone();
    let geom = code_float_geom(
        ui,
        &painter,
        idx,
        lang,
        code,
        folded,
        editable_lang,
        shell_rect,
    );
    let (act_show, lang_show) = code_float_visibility(&ctx, idx, &geom, editable_lang, engaged);
    out.act_rect = geom.act_box;
    out.act_visible = act_show;
    out.lang_rect = geom.lang_rect;
    out.lang_visible = lang_show;
    trace_act_box(geom.act_box, act_show);

    if folded && st.lang_for == Some(idx) {
        // 折叠态没有正文：语言浮层若还开着则一并收起；操作盒仍可悬停呼出。
        close_lang(&mut st);
    }

    let act_reveal = ctx.animate_bool_with_time(
        ui.make_persistent_id(("cb", idx, "act_float_r")),
        act_show,
        0.18,
    );
    let lang_reveal = ctx.animate_bool_with_time(
        ui.make_persistent_id(("cb", idx, "lang_corner_r")),
        lang_show,
        0.16,
    );
    let lang_open = !folded && st.lang_for == Some(idx);
    let copy_done = st.copy_until.get(&idx).is_some_and(|t| *t > now);
    if copy_done {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }

    let mut copied = false;
    let mut fold_clicked = false;
    let mut delete_clicked = false;
    let mut header_clicked = false;

    // ---------- 第一行右上角：复制 / 删除 / 折叠 / 设置 悬浮操作盒 ----------
    if act_show || act_reveal > 0.01 {
        let dy = (1.0 - act_reveal) * -5.0;
        let act_draw = geom.act_box.translate(Vec2::new(0.0, dy));
        let mut pf = painter.clone();
        pf.multiply_opacity(act_reveal);
        let radius = egui::CornerRadius::same(10);
        // 阴影与语言按钮保持同一档（0,5 / blur 14），不再用过大投影把操作盒托出重影。
        pf.add(
            egui::epaint::Shadow {
                offset: [0, 5],
                blur: 14,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 130)
                } else {
                    Color32::from_rgba_unmultiplied(28, 40, 90, 42)
                },
            }
            .as_shape(act_draw, 10.0),
        );
        pf.rect_filled(
            act_draw,
            radius,
            with_alpha(cp.card, if dark { 0.94 } else { 0.94 }),
        );
        pf.rect_stroke(
            act_draw,
            radius,
            Stroke::new(1.0, lerp(cp.line, c_alpha(cp.a, 0.24), 0.55)),
            StrokeKind::Inside,
        );
        let hl = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 148)
        };
        pf.line_segment(
            [
                Pos2::new(act_draw.left() + 10.0, act_draw.top() + 1.0),
                Pos2::new(act_draw.right() - 10.0, act_draw.top() + 1.0),
            ],
            Stroke::new(1.0, hl),
        );
        let sep_dx = act_draw.left() - geom.act_box.left();
        let sep_y = act_draw.center().y;
        pf.line_segment(
            [
                Pos2::new(geom.sep_x + sep_dx, sep_y - 8.0),
                Pos2::new(geom.sep_x + sep_dx, sep_y + 8.0),
            ],
            Stroke::new(1.0, with_alpha(cp.line_strong, 0.62)),
        );

        let draw_rect = |r: Rect| r.translate(Vec2::new(0.0, dy));
        let fold_label = if folded { "展开" } else { "折叠" };
        let copy_label = if copy_done { "已复制" } else { "复制" };

        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.copy_r,
            draw_rect(geom.copy_r),
            ui.make_persistent_id(("cb", idx, "copy")),
            Some(copy_label),
            if copy_done { Ic::Check } else { Ic::Copy },
            copy_done,
            false,
            false,
        ) {
            header_clicked = true;
            if code.is_empty() {
                actions.push(Action::Notify(
                    if is_group {
                        "当前分组是空的"
                    } else {
                        "代码块是空的"
                    }
                    .to_string(),
                ));
            } else {
                copied = true;
                st.copy_until.insert(idx, now + 1.45);
                ctx.request_repaint_after(std::time::Duration::from_millis(1500));
            }
        }
        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.del_r,
            draw_rect(geom.del_r),
            ui.make_persistent_id(("cb", idx, "del")),
            Some("删除"),
            Ic::Trash,
            false,
            true,
            false,
        ) {
            delete_clicked = true;
            header_clicked = true;
            actions.push(Action::AskDeleteBlock(idx));
        }
        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.fold_r,
            draw_rect(geom.fold_r),
            ui.make_persistent_id(("cb", idx, "fold")),
            Some(fold_label),
            Ic::Fold,
            false,
            false,
            false,
        ) {
            fold_clicked = true;
            header_clicked = true;
            actions.push(Action::FoldToggle(idx));
        }
        if draw_group_act_btn_at(
            ui,
            &pf,
            &cp,
            geom.set_r,
            draw_rect(geom.set_r),
            ui.make_persistent_id(("cb", idx, "set")),
            None,
            Ic::Gear,
            false,
            false,
            st.set_for == Some(idx),
        ) {
            header_clicked = true;
            if st.set_for == Some(idx) {
                close_set(&mut st);
            } else {
                close_lang(&mut st);
                st.set_for = Some(idx);
                st.set_anchor = geom.set_r;
                st.set_open_at = Some(now);
            }
        }
        if act_show {
            hover_tip(
                ui,
                geom.copy_r,
                if is_group {
                    "复制当前分组代码"
                } else {
                    "复制代码"
                },
            );
            hover_tip(
                ui,
                geom.del_r,
                if is_group {
                    "删除代码组"
                } else {
                    "删除代码块"
                },
            );
            hover_tip(
                ui,
                geom.fold_r,
                if is_group {
                    if folded {
                        "展开代码组"
                    } else {
                        "折叠代码组"
                    }
                } else if folded {
                    "展开代码块"
                } else {
                    "折叠代码块"
                },
            );
            hover_tip(
                ui,
                geom.set_r,
                if is_group {
                    "代码组设置"
                } else {
                    "代码块设置"
                },
            );
        }
    } else if st.set_for == Some(idx) && prefs.show_toolbar {
        st.set_anchor = geom.set_r;
    }

    // ---------- 语言按钮：右下角（多行）/ 操作盒左侧同一行（单行） ----------
    let mut lang_clicked = false;
    let mut menu_btn: Option<Rect> = None;
    if !folded && (lang_show || lang_reveal > 0.01) {
        let resp = ui
            .interact(
                geom.lang_rect,
                ui.make_persistent_id(("cb", idx, "lang_btn")),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let ht = ctx.animate_bool_with_time(
            ui.make_persistent_id(("cb", idx, "lang_corner_h")),
            resp.hovered() && lang_show,
            0.16,
        );
        lang_clicked = lang_show && resp.clicked();
        if is_group && lang_show && editable_lang && resp.secondary_clicked() {
            if let Some(ptr) = ctx.input(|inp| inp.pointer.interact_pos()) {
                markd_ui_shared::suppress_editor_context_menu(&ctx, ptr);
            }
            menu_btn = Some(geom.lang_rect);
        }
        if lang_clicked {
            header_clicked = true;
            if lang_open {
                close_lang(&mut st);
            } else {
                close_set(&mut st);
                st.lang_for = Some(idx);
                st.lang_query.clear();
                st.lang_focus = true;
                st.lang_active = -1;
                st.lang_anchor = geom.lang_rect;
                st.lang_align_right = true;
            }
        }
        if st.lang_for == Some(idx) {
            st.lang_anchor = geom.lang_rect;
            st.lang_align_right = true;
        }

        if lang_reveal > 0.001 {
            // 隐藏时略向下偏移 + 淡入；位置本身由短代码/多行的补间驱动。
            let draw_rect = geom
                .lang_rect
                .translate(Vec2::new(0.0, (1.0 - lang_reveal) * 6.0));
            let mut p = painter.clone();
            p.multiply_opacity(lang_reveal);
            let lr = egui::CornerRadius::same(10);
            let lfill = if lang_open {
                cp.card
            } else {
                lerp(cp.card, cp.hover, ht * 0.45)
            };
            let lborder = if lang_open {
                c_alpha(cp.a, 0.44)
            } else {
                lerp(with_alpha(cp.line_strong, 0.85), c_alpha(cp.a, 0.30), ht)
            };
            p.add(
                egui::epaint::Shadow {
                    offset: [0, 5],
                    blur: 14,
                    spread: 0,
                    color: if dark {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 130)
                    } else {
                        Color32::from_rgba_unmultiplied(28, 40, 90, 42)
                    },
                }
                .as_shape(draw_rect, 12.0),
            );
            p.rect_filled(draw_rect, lr, lfill);
            p.rect_stroke(draw_rect, lr, Stroke::new(1.0, lborder), StrokeKind::Inside);
            if lang_open {
                p.rect_stroke(
                    draw_rect.expand(3.0),
                    egui::CornerRadius::same(12),
                    Stroke::new(3.0, c_alpha(cp.a, 0.10)),
                    StrokeKind::Inside,
                );
            } else if ht > 0.01 {
                p.rect_stroke(
                    draw_rect.expand(2.0),
                    egui::CornerRadius::same(12),
                    Stroke::new(2.0, c_alpha(cp.a, 0.07 * ht)),
                    StrokeKind::Inside,
                );
            }
            let mid_y = draw_rect.center().y;
            let lang_ic = Rect::from_min_size(
                Pos2::new(draw_rect.left() + 5.0, mid_y - 11.0),
                Vec2::splat(22.0),
            );
            let ic_t = if lang_open { 1.0 } else { ht };
            paint_lang_badge(
                &ctx,
                &p,
                lang_ic,
                &meta.id,
                &meta.id,
                chip_badge_style(cp.dark, lang_open || ic_t > 0.5),
            );
            // 代码组：在语言图标右上角叠一个分组数量小徽标（默认 2 组），
            // 与代码块的同款语言按钮区分开。
            if is_group {
                let total = group.map(|(items, _)| items.len()).unwrap_or(0);
                if total > 0 {
                    let bw = if total >= 10 { 15.0 } else { 13.0 };
                    let badge = Rect::from_center_size(
                        Pos2::new(lang_ic.right() - 3.0, lang_ic.top() + 4.0),
                        Vec2::new(bw, 13.0),
                    );
                    p.rect_filled(badge.expand(1.5), egui::CornerRadius::same(7), lfill);
                    p.rect_filled(badge, egui::CornerRadius::same(6), cp.a);
                    p.text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        total.to_string(),
                        bold(8.5),
                        Color32::WHITE,
                    );
                }
            }
            p.text(
                Pos2::new(lang_ic.right() + 7.0, mid_y),
                Align2::LEFT_CENTER,
                &meta.name,
                bold(11.5),
                cp.ink,
            );
            let chev_c = Pos2::new(draw_rect.right() - 10.0 - 6.5, mid_y);
            let chev_rect = Rect::from_center_size(chev_c, Vec2::splat(13.0));
            let chev_col = if lang_open {
                cp.a
            } else {
                lerp(cp.muted, cp.soft, ht)
            };
            if lang_open {
                let s = 13.0 / 24.0;
                let o = Pos2::new(chev_c.x - 12.0 * s, chev_c.y - 12.0 * s);
                let pt = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
                p.add(egui::Shape::line(
                    vec![pt(6.0, 15.0), pt(12.0, 9.0), pt(18.0, 15.0)],
                    Stroke::new(1.9, chev_col),
                ));
            } else {
                paint_ic(&p, chev_rect, Ic::Chev, chev_col);
            }
        }
        if lang_show {
            if is_group {
                hover_tip(ui, geom.lang_rect, "切换分组或语言 · 右键增删分组");
            } else {
                hover_tip(
                    ui,
                    geom.lang_rect,
                    format!("切换代码块语言（当前：{}）", meta.name),
                );
            }
        }
    }

    trace_lang_button(geom.lang_rect, lang_open, lang_clicked);

    // 右键语言按钮：代码组的分组操作菜单（增加一组 / 删除当前组）。
    if let Some(btn_r) = menu_btn {
        let pointer = ctx
            .input(|inp| inp.pointer.interact_pos())
            .unwrap_or_else(|| {
                Pos2::new(
                    btn_r.left() + 46.0_f32.min(btn_r.width() * 0.5),
                    btn_r.bottom() + 2.0,
                )
            });
        close_lang(&mut st);
        close_set(&mut st);
        st.group_menu = Some(GroupMenuState {
            idx,
            active,
            total: group.map(|(items, _)| items.len()).unwrap_or(1),
            lang: lang.to_string(),
            pos: pointer,
            rect: Rect::NOTHING,
            opened_at: now,
            closed_at: 0.0,
            fresh: true,
            closing: false,
        });
    }

    let group_info = group.map(|(items, active)| (active, items.len()));
    let pop = show_popovers(
        &ctx, theme, idx, lang, code, folded, &prefs, group_info, group, !folded, &mut st, actions,
    );
    if let Some(l) = pop.lang {
        out.new_lang = Some(l);
    }
    if let Some(g) = pop.switch_group {
        out.switch_tab = Some(g);
    }
    if is_group {
        match show_group_menu(&ctx, theme, &mut st) {
            GroupMenuAct::Add => {
                out.add_tab = true;
                close_lang(&mut st);
                close_set(&mut st);
            }
            GroupMenuAct::Remove => {
                out.remove_tab = true;
                close_lang(&mut st);
                close_set(&mut st);
            }
            GroupMenuAct::DeleteBlock => {
                out.header_clicked = true;
                actions.push(Action::AskDeleteBlock(idx));
                close_lang(&mut st);
                close_set(&mut st);
            }
            GroupMenuAct::None => {}
        }
    }
    if st.set_for == Some(idx) && prefs.show_toolbar {
        st.set_anchor = geom.set_r;
    }
    save_pop(&ctx, &st);

    let mut header_rect = Rect::NOTHING;
    if act_show || act_reveal > 0.01 {
        header_rect = header_rect.union(geom.act_box);
    }
    if !folded && (lang_show || lang_reveal > 0.01) {
        header_rect = header_rect.union(geom.lang_rect);
    }
    out.copied = copied;
    out.fold_clicked = fold_clicked;
    out.delete_clicked = delete_clicked;
    out.header_rect = header_rect;
    out.header_clicked = header_clicked;
    out
}

const G_ACT_H: f32 = 27.0;
const G_ACT_ICON: f32 = 12.5;
const G_ACT_FONT: f32 = 10.5;
const G_ACT_GAP: f32 = 4.0;
const G_ACT_PAD: f32 = 6.0;

fn group_act_w(p: &egui::Painter, label: &str, pad: f32) -> f32 {
    G_ACT_ICON + G_ACT_GAP + text_w(p, label, bold(G_ACT_FONT)) + pad * 2.0
}

/// 代码组 44px 顶栏里的小号操作按钮（网页 `.cb-ui.cbg .cb-act`：高 27 / 字号 10.5 / 圆角 8）。
#[allow(clippy::too_many_arguments)]
fn draw_group_act_btn(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    pal: &CP,
    rect: Rect,
    id: egui::Id,
    label: Option<&str>,
    icon: Ic,
    success: bool,
    danger: bool,
    active: bool,
) -> bool {
    draw_group_act_btn_at(
        ui, p, pal, rect, rect, id, label, icon, success, danger, active,
    )
}

/// 同 [`draw_group_act_btn`]，但允许交互矩形（`hit_rect`）与绘制矩形（`draw_rect`）分开：
/// 独立代码块的操作悬浮盒在淡入/淡出时会整体位移，但点击命中仍留在原位，避免首帧移位导致漏点。
#[allow(clippy::too_many_arguments)]
fn draw_group_act_btn_at(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    pal: &CP,
    hit_rect: Rect,
    rect: Rect,
    id: egui::Id,
    label: Option<&str>,
    icon: Ic,
    success: bool,
    danger: bool,
    active: bool,
) -> bool {
    let resp = ui.interact(hit_rect, id, Sense::click());
    let ht = ui
        .ctx()
        .animate_bool_with_time(id.with("gh"), resp.hovered(), 0.16);
    let down = resp.is_pointer_button_down_on();
    let radius = egui::CornerRadius::same(8);
    let (bg, border, fg) = if success {
        (
            pal.ok_soft,
            Some(Stroke::new(1.0, c_alpha(pal.ok, 0.28))),
            pal.ok,
        )
    } else if active {
        (
            pal.a_soft,
            Some(Stroke::new(1.0, c_alpha(pal.a, 0.34))),
            pal.a,
        )
    } else if ht > 0.001 || down {
        let hover_bg = if danger { pal.danger_soft } else { pal.hover };
        let fill = lerp(
            Color32::TRANSPARENT,
            hover_bg,
            if down { ht.max(0.75) } else { ht },
        );
        let sc = if danger { pal.danger } else { pal.line };
        let border = Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(sc.r(), sc.g(), sc.b(), (sc.a() as f32 * ht) as u8),
        );
        let fg = if danger {
            lerp(pal.soft, pal.danger, ht)
        } else {
            lerp(pal.soft, pal.ink, ht)
        };
        (fill, Some(border), fg)
    } else {
        (Color32::TRANSPARENT, None, pal.soft)
    };
    if bg != Color32::TRANSPARENT || border.is_some() {
        p.rect_filled(rect, radius, bg);
        if let Some(st) = border
            && st.width > 0.0
            && st.color.a() > 0
        {
            p.rect_stroke(rect, radius, st, StrokeKind::Inside);
        }
    }
    if let Some(label) = label {
        let font = bold(G_ACT_FONT);
        let tw = text_w(p, label, font.clone());
        let total = G_ACT_ICON + G_ACT_GAP + tw;
        let start = rect.center().x - total * 0.5;
        let icon_r = Rect::from_center_size(
            Pos2::new(start + G_ACT_ICON * 0.5, rect.center().y),
            Vec2::splat(G_ACT_ICON),
        );
        paint_ic(p, icon_r, icon, fg);
        p.text(
            Pos2::new(start + G_ACT_ICON + G_ACT_GAP, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    } else {
        paint_ic(
            p,
            Rect::from_center_size(rect.center(), Vec2::splat(G_ACT_ICON)),
            icon,
            fg,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn fit_label_width(p: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    if text_w(p, text, font.clone()) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        let trial = format!("{out}…");
        if text_w(p, &trial, font.clone()) > max_w {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

/// 画代码组顶部 44px 合并功能栏：右上角语言/分组按钮 + 复制、删除、折叠、设置。
///
/// 1:1 对齐参考网页 `markdown-toolbar.html` 的 `.cb-ui.cbg .cbg-bar-ui`：
/// - 左上角不再保留分组标签；语言/分组按钮位于右上角、紧贴复制按钮前；
/// - 点击语言按钮打开与代码块共用的语言浮层，浮层顶部是分组切换芯片；
/// - 右键语言按钮打开分组操作菜单（增加一组 / 删除当前组），顶栏不再放 +/− 胶囊；
/// - 分组名重复时在浮层芯片里自动追加出现序号（`Java 1` / `Java 2`）；
/// - 其余按钮与设置浮层复用代码块同一套状态、动效与动作。
#[allow(clippy::too_many_arguments)]
pub fn code_group_bar(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    items: &[CodeGroupItem],
    active: usize,
    code: &str,
    folded: bool,
    editable_lang: bool,
    actions: &mut Vec<Action>,
) -> CodeGroupBarOut {
    let ctx = ui.ctx().clone();
    let prefs = code_prefs(&ctx);
    let dark = theme.kind.is_dark();
    let cp = pal(dark);
    let w = ui.available_width();
    let mut out = CodeGroupBarOut::default();
    let mut st = pop_state(&ctx);
    let now = ctx.input(|i| i.time);
    let active = active.min(items.len().saturating_sub(1));
    let lang = items.get(active).map(|i| i.lang.as_str()).unwrap_or("");
    let meta = lang_meta(lang);
    let lines = code.lines().count().max(1);

    // 网页代码组即使收起代码块功能栏，也保留一条 44px 的组顶栏（最小控制簇）。
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
    out.header_rect = bar_rect;
    let p = ui.painter().clone();
    let bar_r = egui::CornerRadius::same(12);
    p.add(
        egui::epaint::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: if dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 70)
            } else {
                Color32::from_rgba_unmultiplied(20, 30, 60, 10)
            },
        }
        .as_shape(bar_rect, 12.0),
    );
    p.rect_filled(bar_rect, bar_r, cp.card);
    p.rect_stroke(
        bar_rect,
        bar_r,
        Stroke::new(1.0, cp.line),
        StrokeKind::Inside,
    );
    let mid_y = bar_rect.center().y;
    let ctrl_top = mid_y - G_ACT_H * 0.5;
    let bar_off = !prefs.show_toolbar;

    // ---------- 右上角操作区几何 ----------
    let fold_label = if folded { "展开" } else { "折叠" };
    let copy_done = st.copy_until.get(&idx).is_some_and(|t| *t > now);
    if copy_done {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
    // 语言按钮（`.cbg-lang-btn`）：高 27，图标 19，按钮文字 10.5，位于复制按钮前。
    let lang_label = fit_label_width(&p, &meta.name, bold(10.5), 74.0);
    let lang_name_w = text_w(&p, &lang_label, bold(10.5));
    let lang_btn_w = 4.0 + 19.0 + 5.0 + lang_name_w + 5.0 + 12.0 + 6.0;
    let (set_r, fold_r, copy_r, del_r, mini_meta_r, sep_fold_x, lang_r) = if bar_off {
        let set_r = Rect::from_min_size(
            Pos2::new(bar_rect.right() - 12.0 - 26.0, mid_y - 13.0),
            Vec2::new(26.0, 26.0),
        );
        let fold_w = group_act_w(&p, &fold_label, 7.0);
        let fold_r = Rect::from_min_size(
            Pos2::new(set_r.left() - 2.0 - fold_w, mid_y - 13.0),
            Vec2::new(fold_w, 26.0),
        );
        let mini = format!("{} · {} 行", meta.name, lines);
        let mw = 6.0 + 6.0 + text_w(&p, &mini, bold(10.5)) + 3.0;
        let mini_meta_r = Rect::from_min_size(
            Pos2::new(fold_r.left() - 2.0 - mw, mid_y - 14.0),
            Vec2::new(mw, 28.0),
        );
        (
            set_r,
            fold_r,
            Rect::NOTHING,
            Rect::NOTHING,
            mini_meta_r,
            0.0,
            Rect::NOTHING,
        )
    } else {
        let mut rx = bar_rect.right() - 5.0;
        let set_r = Rect::from_min_size(Pos2::new(rx - 26.0, ctrl_top), Vec2::new(26.0, G_ACT_H));
        rx = set_r.left() - 1.0;
        let fold_w = group_act_w(&p, &fold_label, G_ACT_PAD);
        let fold_r =
            Rect::from_min_size(Pos2::new(rx - fold_w, ctrl_top), Vec2::new(fold_w, G_ACT_H));
        rx = fold_r.left() - 3.0;
        let sep_fold_x = rx;
        rx -= 1.0 + 3.0;
        let del_w = group_act_w(&p, "删除", G_ACT_PAD);
        let del_r = Rect::from_min_size(Pos2::new(rx - del_w, ctrl_top), Vec2::new(del_w, G_ACT_H));
        rx = del_r.left() - 1.0;
        let copy_w = group_act_w(&p, "已复制", G_ACT_PAD);
        let copy_r =
            Rect::from_min_size(Pos2::new(rx - copy_w, ctrl_top), Vec2::new(copy_w, G_ACT_H));
        // 语言按钮紧贴在复制按钮左侧 5px（网页 `.cb-bar-ui` 的 gap:5px）。
        let lang_r = Rect::from_min_size(
            Pos2::new(copy_r.left() - 5.0 - lang_btn_w, ctrl_top),
            Vec2::new(lang_btn_w, G_ACT_H),
        );
        (
            set_r,
            fold_r,
            copy_r,
            del_r,
            Rect::NOTHING,
            sep_fold_x,
            lang_r,
        )
    };

    // ---------- 右上角语言 / 分组按钮（复制按钮前） ----------
    // 对齐参考网页 `.cb-ui.cbg .cbg-lang-btn`：顶栏左上角不再保留分组标签，
    // 点击按钮在语言浮层顶部切换分组，或修改当前分组语言；右键增删分组。
    let chev_open = st.lang_for == Some(idx);
    let mut menu_btn: Option<Rect> = None;
    if !bar_off && lang_r != Rect::NOTHING {
        let resp = ui.interact(
            lang_r,
            ui.make_persistent_id(("cbg_lang_btn", idx)),
            Sense::click(),
        );
        let ht = ctx.animate_bool_with_time(
            ui.make_persistent_id(("cbg_lang_btn_h", idx)),
            resp.hovered(),
            0.18,
        );
        let down = resp.is_pointer_button_down_on();
        let dr = if down {
            lang_r.shrink(0.5)
        } else if ht > 0.0 && !chev_open {
            lang_r.translate(Vec2::new(0.0, -1.0 * ht))
        } else {
            lang_r
        };
        let radius = egui::CornerRadius::same(8);
        let fill = if chev_open {
            cp.card
        } else if ht > 0.001 || down {
            lerp(cp.pill, cp.card, if down { ht.max(0.75) } else { ht })
        } else {
            cp.pill
        };
        let border = if chev_open {
            lerp(cp.line_strong, c_alpha(cp.a, 0.44), 0.55)
        } else {
            lerp(
                cp.pill_line,
                lerp(cp.line_strong, c_alpha(cp.a, 0.26), 0.55),
                ht,
            )
        };
        // 网页：hover 0 5px 12px -9px rgba(40,50,100,.42)；open 另加 0 0 0 3px primary 10%。
        // epaint 的 spread 不支持负值，用 shrink(7) 的底盒还原负扩散。
        if ht > 0.01 || chev_open {
            let alpha = if chev_open { 0.42 } else { 0.42 * ht };
            p.add(
                egui::epaint::Shadow {
                    offset: [0, 5],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(40, 50, 100, (alpha * 255.0) as u8),
                }
                .as_shape(dr.shrink(7.0), 3.0),
            );
        }
        if chev_open {
            p.rect_stroke(
                dr.expand(3.0),
                egui::CornerRadius::same(10),
                Stroke::new(3.0, c_alpha(cp.a, 0.10)),
                StrokeKind::Inside,
            );
        }
        p.rect_filled(dr, radius, fill);
        p.rect_stroke(dr, radius, Stroke::new(1.0, border), StrokeKind::Inside);

        let mid = dr.center().y;
        let ic_r = Rect::from_min_size(Pos2::new(dr.left() + 4.0, mid - 9.5), Vec2::splat(19.0));
        paint_lang_badge(
            &ctx,
            &p,
            ic_r,
            &meta.id,
            &meta.id,
            chip_badge_style(cp.dark, chev_open || ht > 0.5),
        );
        p.text(
            Pos2::new(ic_r.right() + 5.0, mid),
            Align2::LEFT_CENTER,
            &lang_label,
            bold(10.5),
            cp.ink,
        );
        let chev_c = Pos2::new(dr.right() - 6.0 - 6.0, mid);
        let chev_col = if chev_open {
            cp.a
        } else {
            lerp(cp.muted, cp.soft, ht)
        };
        if chev_open {
            let s = 12.0 / 24.0;
            let o = Pos2::new(chev_c.x - 12.0 * s, chev_c.y - 12.0 * s);
            let pt = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
            p.add(egui::Shape::line(
                vec![pt(6.0, 15.0), pt(12.0, 9.0), pt(18.0, 15.0)],
                Stroke::new(1.9, chev_col),
            ));
        } else {
            paint_ic(
                &p,
                Rect::from_center_size(chev_c, Vec2::splat(12.0)),
                Ic::Chev,
                chev_col,
            );
        }
        hover_tip(ui, lang_r, "切换分组或语言 · 右键增删分组");

        if editable_lang && resp.secondary_clicked() {
            if let Some(ptr) = ctx.input(|inp| inp.pointer.interact_pos()) {
                markd_ui_shared::suppress_editor_context_menu(&ctx, ptr);
            }
            menu_btn = Some(lang_r);
        }
        let clicked = editable_lang && resp.on_hover_cursor(CursorIcon::PointingHand).clicked();
        if clicked {
            out.header_clicked = true;
            if st.lang_for == Some(idx) {
                close_lang(&mut st);
            } else {
                close_set(&mut st);
                st.lang_for = Some(idx);
                st.lang_query.clear();
                st.lang_focus = true;
                st.lang_active = -1;
                st.lang_anchor = lang_r;
                st.lang_align_right = true;
            }
        }
        if st.lang_for == Some(idx) {
            st.lang_anchor = lang_r;
            st.lang_align_right = true;
        }
        trace_lang_button(lang_r, st.lang_for == Some(idx), clicked);
    }

    // ---------- 右键语言按钮：分组操作菜单（替代顶栏 +/− 胶囊） ----------
    if let Some(btn_r) = menu_btn {
        let pointer = ctx
            .input(|inp| inp.pointer.interact_pos())
            .unwrap_or_else(|| {
                Pos2::new(
                    btn_r.left() + 46.0_f32.min(btn_r.width() * 0.5),
                    btn_r.bottom() + 2.0,
                )
            });
        close_lang(&mut st);
        close_set(&mut st);
        st.group_menu = Some(GroupMenuState {
            idx,
            active,
            total: items.len(),
            lang: lang.to_string(),
            pos: pointer,
            rect: Rect::NOTHING,
            opened_at: now,
            closed_at: 0.0,
            fresh: true,
            closing: false,
        });
    }

    // 顶栏内分隔线：折叠按钮左侧一条（收起功能栏时不画）。
    if !bar_off {
        p.line_segment(
            [
                Pos2::new(sep_fold_x, mid_y - 9.0),
                Pos2::new(sep_fold_x, mid_y + 9.0),
            ],
            Stroke::new(1.0, with_alpha(cp.line_strong, 0.62)),
        );
    }

    // ---------- 右侧操作按钮 ----------
    let copy_label = if copy_done { "已复制" } else { "复制" };
    let del_label = if bar_off { None } else { Some("删除") };
    if !bar_off {
        if draw_group_act_btn(
            ui,
            &p,
            &cp,
            set_r,
            ui.make_persistent_id(("cbg", idx, "set")),
            None,
            Ic::Gear,
            false,
            false,
            st.set_for == Some(idx),
        ) {
            out.header_clicked = true;
            if st.set_for == Some(idx) {
                close_set(&mut st);
            } else {
                close_lang(&mut st);
                st.set_for = Some(idx);
                st.set_anchor = set_r;
                st.set_open_at = Some(ui.input(|i| i.time));
            }
        }
        if st.set_for == Some(idx) {
            st.set_anchor = set_r;
        }
        if draw_group_act_btn(
            ui,
            &p,
            &cp,
            fold_r,
            ui.make_persistent_id(("cbg", idx, "fold")),
            Some(fold_label),
            Ic::Fold,
            false,
            false,
            false,
        ) {
            out.fold_clicked = true;
            out.header_clicked = true;
            actions.push(Action::FoldToggle(idx));
        }
        if draw_group_act_btn(
            ui,
            &p,
            &cp,
            del_r,
            ui.make_persistent_id(("cbg", idx, "del")),
            del_label,
            Ic::Trash,
            false,
            true,
            false,
        ) {
            out.delete_clicked = true;
            out.header_clicked = true;
            actions.push(Action::AskDeleteBlock(idx));
        }
        if draw_group_act_btn(
            ui,
            &p,
            &cp,
            copy_r,
            ui.make_persistent_id(("cbg", idx, "copy")),
            Some(copy_label),
            if copy_done { Ic::Check } else { Ic::Copy },
            copy_done,
            false,
            false,
        ) {
            out.header_clicked = true;
            if code.is_empty() {
                actions.push(Action::Notify("当前分组是空的".to_string()));
            } else {
                out.copied = true;
                st.copy_until.insert(idx, now + 1.45);
                ctx.request_repaint_after(std::time::Duration::from_millis(1500));
            }
        }
        hover_tip(ui, copy_r, "复制当前分组代码");
        hover_tip(ui, del_r, "删除代码组");
        hover_tip(
            ui,
            fold_r,
            if folded {
                "展开代码组"
            } else {
                "折叠代码组"
            },
        );
        hover_tip(ui, set_r, "代码组设置");
    } else {
        // 收起功能栏：仅保留最小控制簇（语言行数 + 折叠 + 设置），与网页一致。
        let _ = mini_meta_r;
        p.circle_filled(Pos2::new(mini_meta_r.left() + 3.0, mid_y), 3.0, cp.a);
        p.circle_stroke(
            Pos2::new(mini_meta_r.left() + 3.0, mid_y),
            5.0,
            Stroke::new(1.5, cp.a_soft),
        );
        p.text(
            Pos2::new(mini_meta_r.left() + 12.0, mid_y),
            Align2::LEFT_CENTER,
            format!("{} · {} 行", meta.name, lines),
            bold(10.5),
            cp.muted,
        );
        if draw_group_act_btn(
            ui,
            &p,
            &cp,
            set_r,
            ui.make_persistent_id(("cbg", idx, "mini_set")),
            None,
            Ic::Gear,
            false,
            false,
            st.set_for == Some(idx),
        ) {
            out.header_clicked = true;
            if st.set_for == Some(idx) {
                close_set(&mut st);
            } else {
                close_lang(&mut st);
                st.set_for = Some(idx);
                st.set_anchor = set_r;
                st.set_open_at = Some(ui.input(|i| i.time));
            }
        }
        if st.set_for == Some(idx) {
            st.set_anchor = set_r;
        }
        if draw_group_act_btn(
            ui,
            &p,
            &cp,
            fold_r,
            ui.make_persistent_id(("cbg", idx, "mini_fold")),
            Some(fold_label),
            Ic::Fold,
            false,
            false,
            false,
        ) {
            out.fold_clicked = true;
            out.header_clicked = true;
            actions.push(Action::FoldToggle(idx));
        }
        hover_tip(ui, set_r, "代码组设置");
        hover_tip(
            ui,
            fold_r,
            if folded {
                "展开代码组"
            } else {
                "折叠代码组"
            },
        );
    }

    save_pop(&ctx, &st);
    let pop = show_popovers(
        &ctx,
        theme,
        idx,
        lang,
        code,
        folded,
        &prefs,
        Some((active, items.len())),
        Some((items, active)),
        true,
        &mut st,
        actions,
    );
    if let Some(l) = pop.lang {
        out.new_lang = Some(l);
        out.header_clicked = true;
    }
    if let Some(g) = pop.switch_group {
        out.switch_tab = Some(g);
        out.header_clicked = true;
    }
    match show_group_menu(&ctx, theme, &mut st) {
        GroupMenuAct::Add => {
            out.header_clicked = true;
            out.add_tab = true;
            close_lang(&mut st);
            close_set(&mut st);
        }
        GroupMenuAct::Remove => {
            out.header_clicked = true;
            out.remove_tab = true;
            close_lang(&mut st);
            close_set(&mut st);
        }
        GroupMenuAct::DeleteBlock => {
            out.header_clicked = true;
            actions.push(Action::AskDeleteBlock(idx));
            close_lang(&mut st);
            close_set(&mut st);
        }
        GroupMenuAct::None => {}
    }
    save_pop(&ctx, &st);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GroupMenuAct {
    None,
    Add,
    Remove,
    DeleteBlock,
}

/// 代码组语言按钮（激活标签）的右键「分组操作」菜单，1:1 对齐参考网页 `#cbMenu`：
/// 13px 圆角卡片、188px 宽、上方标题（分组操作 + 当前语言 / 序号）、
/// 「增加一组（右侧）」「删除当前组」以及独立分组的危险项「删除代码组」；
/// 按 160–200ms 淡入 + 缩放上移。
fn show_group_menu(ctx: &egui::Context, theme: &Theme, st: &mut CodePopState) -> GroupMenuAct {
    let Some(mut m) = st.group_menu.clone() else {
        return GroupMenuAct::None;
    };
    let cp = pal(theme.kind.is_dark());
    let screen = ctx.content_rect();

    const MENU_W: f32 = 188.0;
    const MENU_H: f32 = 156.0;
    const PAD: f32 = 6.0;
    const HEAD_H: f32 = 22.0;
    const ITEM_H: f32 = 34.0;
    const SEP_H: f32 = 10.0;
    const RADIUS: u8 = 13;

    let now = ctx.input(|i| i.time);
    if m.fresh {
        m.fresh = false;
    } else if !m.closing {
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let clicked = ctx.input(|i| i.pointer.primary_clicked() || i.pointer.secondary_clicked());
        let outside =
            m.rect != Rect::NOTHING && clicked && pointer.is_some_and(|p| !m.rect.contains(p));
        if escape || outside {
            m.closing = true;
            m.closed_at = now;
        }
    }

    // 网页：opacity .16s ease + transform .2s cubic-bezier(.22,1,.36,1)，这里统一用 180ms。
    let t = if m.closing {
        (1.0 - ((now - m.closed_at) / 0.18).clamp(0.0, 1.0)) as f32
    } else {
        ((now - m.opened_at) / 0.18).clamp(0.0, 1.0) as f32
    };
    if m.closing && t <= 0.001 {
        st.group_menu = None;
        return GroupMenuAct::None;
    }
    if t < 1.0 {
        ctx.request_repaint();
    }

    // 位置：右键点右下方 2px 起，空间不足时向屏幕内夹紧（对应网页 rawL/rawT + clamp）。
    let raw = m.pos + Vec2::new(2.0, 2.0);
    let min_left = screen.left() + 8.0;
    let max_left = (screen.right() - MENU_W - 8.0).max(min_left);
    let min_top = screen.top() + 8.0;
    let max_top = (screen.bottom() - MENU_H - 8.0).max(min_top);
    let left = raw.x.clamp(min_left, max_left);
    let top = raw.y.clamp(min_top, max_top);
    let pos = Pos2::new(left, top);
    let origin_right = raw.x > max_left;
    let origin_bottom = raw.y > max_top;

    let meta = lang_meta(&m.lang);
    let activate = m.active.min(m.total.saturating_sub(1));
    let menu_idx = m.idx;
    let total = m.total;
    let header_font = bold(10.0);
    let meta_font = bold(10.0);
    let label_font = bold(12.0);
    let mark_font = bold(9.5);
    let measure = egui::Painter::new(ctx.clone(), egui::LayerId::background(), screen);
    let header_title = "分组操作";
    let meta_full = format!("{} · {} / {}", meta.name, activate + 1, m.total.max(1));
    let meta_max_w =
        (MENU_W - PAD * 2.0 - 14.0 - 10.0 - text_w(&measure, header_title, header_font.clone()))
            .max(28.0);
    let meta_text = fit_label_width(&measure, &meta_full, meta_font.clone(), meta_max_w);

    let area = egui::Area::new(egui::Id::unique("markd_code_group_menu"))
        .order(Order::Foreground)
        .interactable(!m.closing)
        .fixed_pos(pos)
        .default_size(Vec2::new(MENU_W, MENU_H))
        .show(ctx, |ui| {
            ui.set_opacity(t);
            // 只占位、不创建覆盖整张菜单的 hover 控件，避免抢走下方菜单项的命中。
            let (_, full) = ui.allocate_space(Vec2::new(MENU_W, MENU_H));
            let p = ui.painter().clone();
            p.add(
                egui::epaint::Shadow {
                    offset: [0, 22],
                    blur: 48,
                    spread: 0,
                    color: if cp.dark {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 180)
                    } else {
                        Color32::from_rgba_unmultiplied(25, 35, 80, 72)
                    },
                }
                .as_shape(full, RADIUS as f32),
            );
            p.rect_filled(full, egui::CornerRadius::same(RADIUS), cp.card);
            p.rect_stroke(
                full,
                egui::CornerRadius::same(RADIUS),
                Stroke::new(1.0, cp.line_strong),
                StrokeKind::Inside,
            );

            let inner = full.shrink(PAD);
            let head_cy = inner.top() + HEAD_H * 0.5;
            p.text(
                Pos2::new(inner.left() + 7.0, head_cy),
                Align2::LEFT_CENTER,
                header_title,
                header_font.clone(),
                cp.muted,
            );
            p.text(
                Pos2::new(inner.right() - 7.0, head_cy),
                Align2::RIGHT_CENTER,
                &meta_text,
                meta_font,
                cp.soft,
            );

            let add_r = Rect::from_min_size(
                Pos2::new(inner.left(), inner.top() + HEAD_H),
                Vec2::new(inner.width(), ITEM_H),
            );
            let rem_r = Rect::from_min_size(
                Pos2::new(inner.left(), add_r.bottom() + SEP_H),
                Vec2::new(inner.width(), ITEM_H),
            );
            let sep_r = Rect::from_min_size(
                Pos2::new(inner.left() + 5.0, add_r.bottom() + 5.0),
                Vec2::new((inner.width() - 10.0).max(1.0), 1.0),
            );
            p.rect_filled(sep_r, egui::CornerRadius::same(0), cp.line);

            if draw_group_menu_item(
                ui,
                &cp,
                add_r,
                egui::Id::unique(("cbg_menu_add", menu_idx)),
                "增加一组",
                Some("右侧"),
                Ic::Plus,
                false,
                true,
                label_font.clone(),
                mark_font.clone(),
            ) {
                return GroupMenuAct::Add;
            }
            let can_remove = total > 2;
            if !can_remove {
                ui.set_opacity(t * 0.42);
            }
            let removed = draw_group_menu_item(
                ui,
                &cp,
                rem_r,
                egui::Id::unique(("cbg_menu_remove", menu_idx)),
                "删除当前组",
                Some(if can_remove { "" } else { "最低 2 组" }),
                Ic::Minus,
                true,
                can_remove,
                label_font.clone(),
                mark_font.clone(),
            );
            if !can_remove {
                ui.set_opacity(t);
            }
            if removed {
                return GroupMenuAct::Remove;
            }
            let sep2_r = Rect::from_min_size(
                Pos2::new(inner.left() + 5.0, rem_r.bottom() + 5.0),
                Vec2::new((inner.width() - 10.0).max(1.0), 1.0),
            );
            p.rect_filled(sep2_r, egui::CornerRadius::same(0), cp.line);
            let del_r = Rect::from_min_size(
                Pos2::new(inner.left(), rem_r.bottom() + SEP_H),
                Vec2::new(inner.width(), ITEM_H),
            );
            if draw_group_menu_item(
                ui,
                &cp,
                del_r,
                egui::Id::unique(("cbg_menu_delete_block", menu_idx)),
                "删除代码组",
                None,
                Ic::Trash,
                true,
                true,
                label_font.clone(),
                mark_font.clone(),
            ) {
                return GroupMenuAct::DeleteBlock;
            }
            GroupMenuAct::None
        });

    // 开合动画：0.96→1 缩放 + 上移 3px + 淡入，展开方向跟随菜单位置（对应网页 transform-origin）。
    let layer_id = area.response.layer_id;
    if t < 1.0 {
        let e = 1.0 - (1.0 - t).powi(3);
        let scale = 0.96 + 0.04 * e;
        let anchor_x = if origin_right { pos.x + MENU_W } else { pos.x };
        let anchor_y = if origin_bottom { pos.y + MENU_H } else { pos.y };
        let ty = -3.0 * (1.0 - e);
        let translation = Vec2::new(anchor_x * (1.0 - scale), anchor_y * (1.0 - scale) + ty);
        ctx.set_transform_layer(layer_id, egui::emath::TSTransform::new(translation, scale));
    } else {
        ctx.set_transform_layer(layer_id, egui::emath::TSTransform::IDENTITY);
    }

    let act = area.inner;
    if act != GroupMenuAct::None {
        m.closing = true;
        m.closed_at = now;
        st.group_menu = Some(m);
        return act;
    }
    m.rect = area.response.rect;
    st.group_menu = Some(m);
    GroupMenuAct::None
}

#[allow(clippy::too_many_arguments)]
fn draw_group_menu_item(
    ui: &mut egui::Ui,
    cp: &CP,
    rect: Rect,
    id: egui::Id,
    label: &str,
    marker: Option<&str>,
    icon: Ic,
    danger: bool,
    enabled: bool,
    label_font: FontId,
    mark_font: FontId,
) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    let ht = if enabled {
        ui.ctx()
            .animate_bool_with_time(id.with("h"), resp.hovered(), 0.15)
    } else {
        0.0
    };
    let down = enabled && resp.is_pointer_button_down_on();
    let dr = if down { rect.shrink(0.5) } else { rect };
    let p = ui.painter().clone();
    let bg_t = if down { ht.max(0.85) } else { ht };
    let bg = if danger {
        lerp(Color32::TRANSPARENT, cp.danger_soft, bg_t)
    } else {
        lerp(Color32::TRANSPARENT, cp.hover, bg_t)
    };
    if bg != Color32::TRANSPARENT {
        p.rect_filled(dr, egui::CornerRadius::same(9), bg);
    }

    let mi_r = Rect::from_min_size(
        Pos2::new(dr.left() + 6.0, dr.center().y - 11.0),
        Vec2::splat(22.0),
    );
    let (mi_bg, mi_border, mi_fg, label_col) = if danger {
        let fg = lerp(cp.danger, Color32::WHITE, ht);
        (
            lerp(cp.danger_soft, cp.danger, ht),
            lerp(c_alpha(cp.danger, 0.20), cp.danger, ht),
            fg,
            cp.danger,
        )
    } else {
        if ht > 0.01 {
            p.add(
                // 网页：0 4px 10px -7px rgba(99,102,241,.65)。
                // epaint 的 spread 不支持负值，用缩小 7px 的底盒等价还原收紧的光晕。
                egui::epaint::Shadow {
                    offset: [0, 4],
                    blur: 10,
                    spread: 0,
                    color: c_alpha(cp.a, 0.65 * ht),
                }
                .as_shape(mi_r.shrink(7.0), 2.0),
            );
        }
        (
            lerp(cp.pill, cp.a_soft, ht),
            lerp(cp.pill_line, c_alpha(cp.a, 0.24), ht),
            lerp(cp.soft, cp.a, ht),
            cp.ink,
        )
    };
    if danger && ht > 0.5 {
        p.add(
            // 网页：0 5px 12px -7px color-mix(danger 72%)。
            egui::epaint::Shadow {
                offset: [0, 5],
                blur: 12,
                spread: 0,
                color: c_alpha(cp.danger, 0.72 * ht),
            }
            .as_shape(mi_r.shrink(7.0), 2.0),
        );
    }
    p.rect_filled(mi_r, egui::CornerRadius::same(7), mi_bg);
    p.rect_stroke(
        mi_r,
        egui::CornerRadius::same(7),
        Stroke::new(1.0, mi_border),
        StrokeKind::Inside,
    );
    paint_ic(
        &p,
        Rect::from_center_size(mi_r.center(), Vec2::splat(12.0)),
        icon,
        mi_fg,
    );
    p.text(
        Pos2::new(mi_r.right() + 9.0, dr.center().y),
        Align2::LEFT_CENTER,
        label,
        label_font,
        label_col,
    );
    if let Some(marker) = marker
        && !marker.is_empty()
    {
        p.text(
            Pos2::new(dr.right() - 8.0, dr.center().y),
            Align2::RIGHT_CENTER,
            marker,
            mark_font,
            cp.muted,
        );
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    } else {
        resp.on_hover_cursor(CursorIcon::NotAllowed);
        false
    }
}

/// 语言浮层返回值：选中的新语言，或切换到代码组里的另一个分组。
#[derive(Default)]
struct LangPopOut {
    lang: Option<String>,
    switch_group: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
fn show_popovers(
    ctx: &egui::Context,
    theme: &Theme,
    idx: usize,
    lang: &str,
    code: &str,
    folded: bool,
    prefs: &CodePrefs,
    group_info: Option<(usize, usize)>,
    group_items: Option<(&[CodeGroupItem], usize)>,
    show_lang: bool,
    st: &mut CodePopState,
    actions: &mut Vec<Action>,
) -> LangPopOut {
    let mut out = LangPopOut::default();
    if show_lang && st.lang_for == Some(idx) {
        out = show_lang_popover(ctx, theme, idx, lang, group_items, st);
    }
    if st.set_for == Some(idx) {
        show_set_popover(
            ctx, theme, idx, lang, code, folded, prefs, group_info, st, actions,
        );
    }
    out
}

/// 计算浮层位置；返回 `(位置, 是否默认向下展开)`。
/// 第二项与网页 `pop.dataset.side` 一致：只有真正翻到锚点上方时才为 `false`，
/// 即使弹窗因视口空间不足被夹紧、与锚点重叠，箭头仍留在顶部指向锚点。
fn pop_pos(anchor: Rect, w: f32, h: f32, align_right: bool, screen: Rect) -> (Pos2, bool) {
    let gap = 8.0;
    let mut top = anchor.bottom() + gap;
    let mut below = true;
    if top + h > screen.bottom() - 10.0 && anchor.top() - gap - h > screen.top() + 10.0 {
        below = false;
        top = anchor.top() - gap - h;
    }
    top = top.clamp(
        screen.top() + 10.0,
        (screen.bottom() - h - 10.0).max(screen.top() + 10.0),
    );
    let mut left = if align_right {
        anchor.right() - w
    } else {
        anchor.left()
    };
    left = left.clamp(
        screen.left() + 12.0,
        (screen.right() - w - 12.0).max(screen.left() + 12.0),
    );
    (Pos2::new(left, top), below)
}

fn pop_frame(cp: &CP) -> egui::Frame {
    let shadow = egui::epaint::Shadow {
        offset: [0, 22],
        blur: 48,
        spread: 0,
        color: if cp.dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 180)
        } else {
            Color32::from_rgba_unmultiplied(25, 35, 80, 72)
        },
    };
    egui::Frame::new()
        .fill(cp.card)
        .stroke(Stroke::new(1.0, cp.line_strong))
        .corner_radius(16.0)
        .inner_margin(egui::Margin::same(0))
        .shadow(shadow)
}

fn outside_click(ctx: &egui::Context, pop_rect: Rect, anchor: Rect) -> bool {
    ctx.input(|i| {
        i.pointer.primary_clicked()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !pop_rect.contains(p) && !anchor.contains(p))
    })
}

/// 网页 CSS `cubic-bezier(.34,1.3,.64,1)` 的近似回弹缓动，用于设置弹窗开合。
fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.15_f32;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

/// 按给定宽度折行排版一段文字，返回可直接绘制的 galley。
fn layout_wrap_galley(
    ctx: &egui::Context,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let w = max_width.max(1.0);
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, w);
    job.wrap.max_width = w;
    job.wrap.break_anywhere = true;
    ctx.fonts_mut(|f| f.layout_job(job))
}

/// 代码块设置浮层的网页同款开关：36×21 胶囊，开启后紫色渐变、白色圆点右移 15px。
#[allow(clippy::too_many_arguments)]
fn cb_switch(
    ctx: &egui::Context,
    ui: &egui::Ui,
    p: &egui::Painter,
    cp: &CP,
    rect: Rect,
    id: egui::Id,
    on: bool,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    let t = ctx.animate_bool_with_time(id.with("cb_sw_t"), on, 0.2);
    if on {
        // 开启态下方柔和的紫色投影（近似 box-shadow: 0 4px 10px -5px rgba(99,102,241,.65)）
        let sh = rect
            .translate(Vec2::new(0.0, 2.0))
            .expand2(Vec2::new(0.5, 0.5));
        p.rect_filled(sh, egui::CornerRadius::same(11), c_alpha(cp.a, 0.20));
        gradient_square(p, rect, 10, cp.a, cp.a2);
    } else {
        p.rect_filled(rect, egui::CornerRadius::same(10), cp.pill);
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(10),
            Stroke::new(1.0, cp.pill_line),
            StrokeKind::Inside,
        );
    }
    let knob_x = rect.left() + 2.0 + 15.0 * t;
    p.circle_filled(
        Pos2::new(knob_x + 7.5, rect.center().y),
        7.5,
        if on { Color32::WHITE } else { cp.muted },
    );
    resp
}

/// 代码块设置轻弹窗：1:1 对齐参考网页 `#cbSetPop`，含「折叠时保留预览」卡片。
#[allow(clippy::too_many_arguments)]
fn show_set_popover(
    ctx: &egui::Context,
    theme: &Theme,
    idx: usize,
    lang: &str,
    code: &str,
    folded: bool,
    prefs: &CodePrefs,
    group_info: Option<(usize, usize)>,
    st: &mut CodePopState,
    actions: &mut Vec<Action>,
) {
    let cp = pal(theme.kind.is_dark());
    let screen = ctx.content_rect();
    let now = ctx.input(|i| i.time);
    if st.set_open_at.is_none() {
        st.set_open_at = Some(now);
    }
    let opened_for = (now - st.set_open_at.unwrap_or(now)).max(0.0);
    let open_t = (opened_for / 0.26).clamp(0.0, 1.0) as f32;
    let alpha = (opened_for / 0.18).clamp(0.0, 1.0) as f32;
    if open_t < 1.0 {
        ctx.request_repaint();
    }

    const OUTER_W: f32 = 306.0;
    const PAD_X: f32 = 13.0;
    const PAD_T: f32 = 13.0;
    const PAD_B: f32 = 10.0;
    const INNER: f32 = 280.0;

    let meta = lang_meta(lang);
    let lines = code.lines().count().max(1);

    let title_font = bold(12.5);
    let sub_font = prop(10.5);
    let row_t_font = bold(11.5);
    let row_d_font = prop(10.5);
    let act_font = bold(10.8);
    let note_font = prop(10.0);

    let row_t_h = ctx.fonts_mut(|f| f.row_height(&row_t_font));
    let header_h = (ctx.fonts_mut(|f| f.row_height(&title_font))
        + 3.0
        + ctx.fonts_mut(|f| f.row_height(&sub_font)))
    .max(31.0);

    const ROW_PAD_Y: f32 = 7.0;
    const ROW_DESC_GAP: f32 = 2.0;
    const ROW_GAP: f32 = 6.0;

    // 功能栏开关已按需求隐藏：代码块与代码组都默认使用右上角悬浮操作盒 +
    // 右下角语言按钮的布局，不再在设置里暴露「显示功能栏」。
    let rows = [
        (
            "显示行号",
            "显示行号，左侧可标记断点。",
            prefs.show_line_numbers,
        ),
        ("自动换行", "长行自动折行，打印不截断。", prefs.wrap),
    ];
    // 左右 padding 1px，右侧 36px 开关 + 10px 间距。
    let desc_w = INNER - 2.0 - 36.0 - 10.0;
    let desc_galleys: Vec<std::sync::Arc<egui::Galley>> = rows
        .iter()
        .map(|(_, d, _)| layout_wrap_galley(ctx, d, row_d_font.clone(), cp.muted, desc_w))
        .collect();
    let row_heights: Vec<f32> = desc_galleys
        .iter()
        .map(|g| ROW_PAD_Y + row_t_h + ROW_DESC_GAP + g.size().y + ROW_PAD_Y)
        .collect();
    let row1_top = header_h + 6.0;
    let row2_top = row1_top + row_heights[0] + ROW_GAP;
    let rows_bottom = row2_top + row_heights[1];

    // 代码转图片卡片：位于「自动换行」下方，一键导出带主题样式的 PNG。
    const EXPORT_CARD_H: f32 = 54.0;
    let export_top = rows_bottom + 8.0;

    // 折叠时保留预览卡片：标题 + 开关 / 说明 / 预览行数步进器 + 常用值 chips。
    const FOLD_CARD_H: f32 = 92.0;
    let fold_top = export_top + EXPORT_CARD_H + 8.0;
    let actions_top = fold_top + FOLD_CARD_H + 8.0;
    let actions_bottom = actions_top + 31.0;

    let note_top = actions_bottom + 8.0;
    let note_text = "所有设置自动保存，重新打开文档仍然保留。";
    let note_text_w = INNER - 18.0 - 6.0 - 12.0;
    let note_galley = layout_wrap_galley(ctx, note_text, note_font.clone(), cp.muted, note_text_w);
    let note_h = 8.0 + note_galley.size().y.max(12.0) + 8.0;
    let content_h = note_top + note_h;
    let total_h = PAD_T + content_h + PAD_B;

    let (pos, below) = pop_pos(st.set_anchor, OUTER_W, total_h, true, screen);
    let anchor = st.set_anchor;
    let mut close = false;

    let area = egui::Area::new(egui::Id::unique("markd_code_set_pop"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            let frame = egui::Frame::new()
                .fill(cp.card)
                .stroke(Stroke::new(1.0, cp.line_strong))
                .corner_radius(17.0)
                .inner_margin(egui::Margin {
                    left: PAD_X as i8,
                    right: PAD_X as i8,
                    top: PAD_T as i8,
                    bottom: PAD_B as i8,
                })
                .shadow(egui::epaint::Shadow {
                    offset: [0, 24],
                    blur: 56,
                    spread: 0,
                    color: if cp.dark {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 205)
                    } else {
                        Color32::from_rgba_unmultiplied(25, 35, 80, 78)
                    },
                });
            frame.show(ui, |ui| {
                ui.set_width(INNER);
                let (r, _) = ui.allocate_exact_size(Vec2::new(INNER, content_h), Sense::hover());
                let p = ui.painter().clone();
                let o = r.min;
                let t = |x: f32, y: f32| Pos2::new(o.x + x, o.y + y);
                // 吞掉面板空白处的点击，避免穿透到后面的代码块。
                let _ = ui.interact(r, ui.make_persistent_id("cb_set_surface"), Sense::click());

                // ---------- 头部 ----------
                let ic_r = Rect::from_min_size(t(0.0, 0.0), Vec2::splat(31.0));
                p.rect_filled(ic_r, egui::CornerRadius::same(10), cp.a_soft);
                p.rect_stroke(
                    ic_r,
                    egui::CornerRadius::same(10),
                    Stroke::new(1.0, c_alpha(cp.a, 0.18)),
                    StrokeKind::Inside,
                );
                paint_ic(
                    &p,
                    Rect::from_center_size(ic_r.center(), Vec2::splat(15.0)),
                    Ic::Gear,
                    cp.a,
                );
                let title_h = ctx.fonts_mut(|f| f.row_height(&title_font));
                p.text(
                    t(40.0, 0.0),
                    Align2::LEFT_TOP,
                    if group_info.is_some() {
                        "代码组设置"
                    } else {
                        "代码块设置"
                    },
                    title_font.clone(),
                    cp.ink,
                );
                let sub = if let Some((active, total)) = group_info {
                    format!(
                        "{} · 分组 {} / {} · {} 行{}",
                        meta.name,
                        active.min(total.saturating_sub(1)) + 1,
                        total.max(1),
                        lines,
                        if folded { " · 已折叠" } else { "" }
                    )
                } else {
                    format!(
                        "{} · {} 行{}",
                        meta.name,
                        lines,
                        if folded { " · 已折叠" } else { "" }
                    )
                };
                p.text(
                    t(40.0, title_h + 3.0),
                    Align2::LEFT_TOP,
                    sub,
                    sub_font.clone(),
                    cp.muted,
                );
                let x_r = Rect::from_min_size(t(INNER - 25.0, 0.0), Vec2::splat(25.0));
                let x_resp = ui.interact(x_r, ui.make_persistent_id("cb_set_x"), Sense::click());
                let x_ht = ctx.animate_bool_with_time(
                    ui.make_persistent_id("cb_set_x_h"),
                    x_resp.hovered(),
                    0.14,
                );
                if x_ht > 0.0 {
                    p.rect_filled(
                        x_r,
                        egui::CornerRadius::same(8),
                        lerp(Color32::TRANSPARENT, cp.hover, x_ht),
                    );
                }
                paint_ic(
                    &p,
                    Rect::from_center_size(x_r.center(), Vec2::splat(12.0)),
                    Ic::X,
                    lerp(cp.muted, cp.ink, x_ht),
                );
                if x_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    close = true;
                }

                // ---------- 两行开关：显示行号 / 自动换行 ----------
                let row_tops = [row1_top, row2_top];
                for i in 0..rows.len() {
                    let top = row_tops[i];
                    let (rtitle, _rdesc, on) = rows[i];
                    p.line_segment([t(0.0, top), t(INNER, top)], Stroke::new(1.0, cp.line));
                    let content_top = top + ROW_PAD_Y;
                    p.text(
                        t(1.0, content_top),
                        Align2::LEFT_TOP,
                        rtitle,
                        row_t_font.clone(),
                        cp.ink,
                    );
                    let dg = desc_galleys[i].clone();
                    p.galley(t(1.0, content_top + row_t_h + ROW_DESC_GAP), dg, cp.muted);
                    let content_h = row_t_h + ROW_DESC_GAP + desc_galleys[i].size().y;
                    let sw_r = Rect::from_min_size(
                        t(INNER - 1.0 - 36.0, content_top + (content_h - 21.0) * 0.5),
                        Vec2::new(36.0, 21.0),
                    );
                    let sw_resp = cb_switch(
                        ctx,
                        ui,
                        &p,
                        &cp,
                        sw_r,
                        ui.make_persistent_id(("cb_set_sw", i)),
                        on,
                    );
                    if sw_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        if i == 0 {
                            actions.push(Action::SetCodeLineNumbers(!prefs.show_line_numbers));
                        } else {
                            actions.push(Action::ToggleCodeWrap);
                        }
                    }
                }

                // ---------- 代码转图片 ----------
                let ex_r = Rect::from_min_size(t(0.0, export_top), Vec2::new(INNER, EXPORT_CARD_H));
                let ex_resp = ui.interact(
                    ex_r,
                    ui.make_persistent_id("cb_set_export_img"),
                    Sense::click(),
                );
                let ex_ht = ctx.animate_bool_with_time(
                    ui.make_persistent_id("cb_set_export_img_h"),
                    ex_resp.hovered(),
                    0.16,
                );
                p.rect_filled(
                    ex_r,
                    egui::CornerRadius::same(11),
                    lerp(cp.pill, cp.a_soft, 0.6 * ex_ht),
                );
                p.rect_stroke(
                    ex_r,
                    egui::CornerRadius::same(11),
                    Stroke::new(1.0, lerp(cp.pill_line, cp.a, 0.36 * ex_ht)),
                    StrokeKind::Inside,
                );
                let ex_ic_r = Rect::from_min_size(
                    t(10.0, export_top + (EXPORT_CARD_H - 28.0) * 0.5),
                    Vec2::splat(28.0),
                );
                p.rect_filled(ex_ic_r, egui::CornerRadius::same(8), cp.a_soft);
                paint_ic(
                    &p,
                    Rect::from_center_size(ex_ic_r.center(), Vec2::splat(14.0)),
                    Ic::Image,
                    cp.a,
                );
                p.text(
                    t(46.0, export_top + 9.0),
                    Align2::LEFT_TOP,
                    "代码转图片",
                    row_t_font.clone(),
                    cp.ink,
                );
                p.text(
                    t(46.0, export_top + 27.5),
                    Align2::LEFT_TOP,
                    "生成可分享的 PNG 图片",
                    prop(10.0),
                    cp.muted,
                );
                const EX_BTN_W: f32 = 80.0;
                const EX_BTN_H: f32 = 28.0;
                let ex_btn_r = Rect::from_min_size(
                    t(
                        INNER - 10.0 - EX_BTN_W,
                        export_top + (EXPORT_CARD_H - EX_BTN_H) * 0.5,
                    ),
                    Vec2::new(EX_BTN_W, EX_BTN_H),
                );
                p.rect_filled(
                    ex_btn_r,
                    egui::CornerRadius::same(8),
                    lerp(cp.a, cp.a2, ex_ht),
                );
                let ex_font = bold(10.6);
                let ex_label = "导出图片";
                let ex_tw = text_w(&p, ex_label, ex_font.clone());
                let ex_total = 13.0 + 5.0 + ex_tw;
                let ex_sx = ex_btn_r.center().x - ex_total * 0.5;
                paint_ic(
                    &p,
                    Rect::from_center_size(
                        Pos2::new(ex_sx + 6.5, ex_btn_r.center().y),
                        Vec2::splat(12.5),
                    ),
                    Ic::Image,
                    Color32::WHITE,
                );
                p.text(
                    Pos2::new(ex_sx + 18.0, ex_btn_r.center().y),
                    Align2::LEFT_CENTER,
                    ex_label,
                    ex_font,
                    Color32::WHITE,
                );
                if ex_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    actions.push(Action::ExportCodeImage(
                        idx,
                        lang.to_string(),
                        code.to_string(),
                    ));
                    close = true;
                }

                // ---------- 折叠时保留预览卡片 ----------
                let fc_r = Rect::from_min_size(t(0.0, fold_top), Vec2::new(INNER, FOLD_CARD_H));
                p.rect_filled(fc_r, egui::CornerRadius::same(11), cp.pill);
                p.rect_stroke(
                    fc_r,
                    egui::CornerRadius::same(11),
                    Stroke::new(1.0, cp.pill_line),
                    StrokeKind::Inside,
                );
                p.text(
                    t(10.0, fold_top + 10.0),
                    Align2::LEFT_TOP,
                    "折叠时保留预览",
                    row_t_font.clone(),
                    cp.ink,
                );
                let fp_sw = cb_switch(
                    ctx,
                    ui,
                    &p,
                    &cp,
                    Rect::from_min_size(
                        t(INNER - 10.0 - 36.0, fold_top + 7.0),
                        Vec2::new(36.0, 21.0),
                    ),
                    ui.make_persistent_id("cb_set_sw_fold"),
                    prefs.fold_preview,
                );
                if fp_sw.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    actions.push(Action::SetCodeFoldPreview(!prefs.fold_preview));
                }
                let fold_n = prefs.fold_preview_lines.clamp(1, 50);
                let fold_hint = if prefs.fold_preview {
                    format!("超过 {fold_n} 行时，仅保留前 {fold_n} 行")
                } else {
                    "关闭后折叠会收起全部代码".to_string()
                };
                p.text(
                    t(10.0, fold_top + 32.0),
                    Align2::LEFT_TOP,
                    fold_hint,
                    prop(10.0),
                    cp.muted,
                );
                let dim_t = if prefs.fold_preview { 1.0 } else { 0.42 };
                // 步进器 [- N +]
                let ctrl_top = fold_top + 55.0;
                let step_x = 10.0;
                let step_r = |x: f32, w: f32| -> Rect {
                    Rect::from_min_size(t(x, ctrl_top), Vec2::new(w, 26.0))
                };
                let minus_r = step_r(step_x, 24.0);
                let val_r = step_r(step_x + 24.0, 28.0);
                let plus_r = step_r(step_x + 52.0, 24.0);
                for (r, sym) in [(minus_r, "-"), (plus_r, "+")] {
                    let resp = ui.interact(
                        r,
                        ui.make_persistent_id(("cb_fold_step", sym)),
                        Sense::click(),
                    );
                    let ht = if prefs.fold_preview {
                        ctx.animate_bool_with_time(
                            ui.make_persistent_id(("cb_fold_step_h", sym)),
                            resp.hovered(),
                            0.12,
                        )
                    } else {
                        0.0
                    };
                    p.rect_filled(r, egui::CornerRadius::same(7), lerp(cp.card, cp.hover, ht));
                    p.rect_stroke(
                        r,
                        egui::CornerRadius::same(7),
                        Stroke::new(1.0, lerp(cp.line_strong, cp.a, 0.4 * ht)),
                        StrokeKind::Inside,
                    );
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        sym,
                        bold(13.0),
                        with_alpha(cp.soft, dim_t),
                    );
                    if prefs.fold_preview
                        && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                    {
                        let cur = prefs.fold_preview_lines.clamp(1, 50);
                        let next = if sym == "-" {
                            cur.saturating_sub(1).max(1)
                        } else {
                            (cur + 1).min(50)
                        };
                        actions.push(Action::SetCodeFoldPreviewLines(next));
                    }
                }
                p.rect_filled(
                    val_r.expand2(Vec2::new(-1.0, 0.0)),
                    egui::CornerRadius::same(0),
                    cp.card,
                );
                p.text(
                    val_r.center(),
                    Align2::CENTER_CENTER,
                    prefs.fold_preview_lines.clamp(1, 50).to_string(),
                    bold(11.0),
                    with_alpha(cp.ink, dim_t),
                );
                // 常用行数 chips 5 / 10 / 15 / 20
                let chips = [5usize, 10, 15, 20];
                for (ci, val) in chips.iter().enumerate() {
                    let cr = Rect::from_min_size(
                        t(step_x + 84.0 + ci as f32 * 40.0, ctrl_top + 1.0),
                        Vec2::new(36.0, 24.0),
                    );
                    let resp = ui.interact(
                        cr,
                        ui.make_persistent_id(("cb_fold_chip", ci)),
                        Sense::click(),
                    );
                    let ht = if prefs.fold_preview {
                        ctx.animate_bool_with_time(
                            ui.make_persistent_id(("cb_fold_chip_h", ci)),
                            resp.hovered(),
                            0.12,
                        )
                    } else {
                        0.0
                    };
                    let active = prefs.fold_preview_lines.clamp(1, 50) == *val;
                    let fill = if active {
                        cp.a_soft
                    } else {
                        lerp(cp.card, cp.hover, ht)
                    };
                    p.rect_filled(cr, egui::CornerRadius::same(7), fill);
                    let border = if active {
                        c_alpha(cp.a, 0.42)
                    } else {
                        lerp(cp.line, cp.a, 0.28 * ht)
                    };
                    p.rect_stroke(
                        cr,
                        egui::CornerRadius::same(7),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                    p.text(
                        cr.center(),
                        Align2::CENTER_CENTER,
                        val.to_string(),
                        bold(10.5),
                        if active {
                            cp.a
                        } else {
                            with_alpha(cp.soft, dim_t)
                        },
                    );
                    if prefs.fold_preview
                        && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                    {
                        actions.push(Action::SetCodeFoldPreviewLines(*val));
                    }
                }

                // ---------- 折叠全部 / 展开全部 ----------
                let bw = (INNER - 6.0) * 0.5;
                let acts = [
                    ("foldAll", Ic::FoldAll, "折叠全部代码块", true),
                    ("expandAll", Ic::ExpandAll, "展开全部代码块", false),
                ];
                for (i, (_, ic, label, fold)) in acts.iter().enumerate() {
                    let br = Rect::from_min_size(
                        t(i as f32 * (bw + 6.0), actions_top),
                        Vec2::new(bw, 31.0),
                    );
                    let resp =
                        ui.interact(br, ui.make_persistent_id(("cb_set_act", i)), Sense::click());
                    let ht = ctx.animate_bool_with_time(
                        ui.make_persistent_id(("cb_set_act_h", i)),
                        resp.hovered(),
                        0.16,
                    );
                    let dr = br.translate(Vec2::new(0.0, -1.0 * ht));
                    p.rect_filled(dr, egui::CornerRadius::same(9), lerp(cp.card, cp.hover, ht));
                    p.rect_stroke(
                        dr,
                        egui::CornerRadius::same(9),
                        Stroke::new(1.0, lerp(cp.line_strong, cp.a, 0.32 * ht)),
                        StrokeKind::Inside,
                    );
                    let fg = lerp(cp.soft, cp.a, ht);
                    let font = act_font.clone();
                    let tw = text_w(&p, label, font.clone());
                    let total = 12.0 + 5.0 + tw;
                    let sx = dr.center().x - total * 0.5;
                    paint_ic(
                        &p,
                        Rect::from_center_size(
                            Pos2::new(sx + 6.0, dr.center().y),
                            Vec2::splat(12.0),
                        ),
                        *ic,
                        fg,
                    );
                    p.text(
                        Pos2::new(sx + 17.0, dr.center().y),
                        Align2::LEFT_CENTER,
                        *label,
                        font,
                        fg,
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        actions.push(Action::FoldAllCodes(*fold));
                        close = true;
                    }
                }

                // ---------- 底部说明框 ----------
                let note_r = Rect::from_min_size(t(0.0, note_top), Vec2::new(INNER, note_h));
                p.rect_filled(note_r, egui::CornerRadius::same(9), cp.pill);
                p.rect_stroke(
                    note_r,
                    egui::CornerRadius::same(9),
                    Stroke::new(1.0, cp.pill_line),
                    StrokeKind::Inside,
                );
                paint_ic(
                    &p,
                    Rect::from_min_size(t(9.0, note_top + 10.0), Vec2::splat(12.0)),
                    Ic::Info,
                    cp.a,
                );
                p.galley(t(27.0, note_top + 8.0), note_galley.clone(), cp.muted);

                // ---------- 指向动画锚点的箭头（网页 .cb-pop-arrow） ----------
                let arrow_screen_x = anchor
                    .center()
                    .x
                    .clamp(pos.x + 22.0, pos.x + OUTER_W - 22.0);
                let ax = arrow_screen_x - o.x;
                let ay = if below {
                    (pos.y - 0.5) - o.y
                } else {
                    (pos.y + total_h + 0.5) - o.y
                };
                let d = 7.1_f32;
                // ax/ay 是相对内容原点的偏移，绘制时补回 o，得到真正的屏幕坐标。
                let (px, py) = (o.x + ax, o.y + ay);
                let pts = [
                    Pos2::new(px, py - d),
                    Pos2::new(px + d, py),
                    Pos2::new(px, py + d),
                    Pos2::new(px - d, py),
                ];
                // 箭头落在 Frame 内容区之外，放大裁剪区后绘制，避免被内容矩形裁掉。
                // 注意 `with_clip_rect` 只会取交集，这里需要 `set_clip_rect` 才能突破裁剪。
                let mut ap = p.clone();
                ap.set_clip_rect(screen.expand(16.0));
                ap.add(egui::Shape::convex_polygon(
                    pts.to_vec(),
                    cp.card,
                    Stroke::NONE,
                ));
                let st_line = Stroke::new(1.0, cp.line_strong);
                if below {
                    ap.line_segment([pts[0], pts[3]], st_line);
                    ap.line_segment([pts[0], pts[1]], st_line);
                } else {
                    ap.line_segment([pts[2], pts[3]], st_line);
                    ap.line_segment([pts[2], pts[1]], st_line);
                }
            });
        });

    // 开合动画：transform-origin 右上角，0.96→1 回弹缩放 + 上移 6px + 淡入。
    let layer_id = area.response.layer_id;
    if open_t < 1.0 {
        let e = ease_out_back(open_t);
        let scale = 0.96 + 0.04 * e;
        let anchor_pt = Pos2::new(pos.x + OUTER_W, pos.y);
        let ty = -6.0 * (1.0 - e);
        let translation = Vec2::new(
            anchor_pt.x * (1.0 - scale),
            anchor_pt.y * (1.0 - scale) + ty,
        );
        ctx.set_transform_layer(layer_id, egui::emath::TSTransform::new(translation, scale));
    } else {
        ctx.set_transform_layer(layer_id, egui::emath::TSTransform::IDENTITY);
    }

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if outside_click(ctx, area.response.rect, anchor) {
        close = true;
    }
    if close {
        close_set(st);
        ctx.request_repaint();
    }
}

#[allow(clippy::too_many_arguments)]
fn show_lang_popover(
    ctx: &egui::Context,
    theme: &Theme,
    idx: usize,
    lang: &str,
    group_items: Option<(&[CodeGroupItem], usize)>,
    st: &mut CodePopState,
) -> LangPopOut {
    let cp = pal(theme.kind.is_dark());
    let screen = ctx.content_rect();
    let w = LANG_POP_W;
    // 代码组比普通代码块多一块顶部「分组切换」区域，定位时把估算高度一并计入，
    // 避免靠近视口底部时错误地判断成可以向下展开。
    let est_h = match (group_items.is_some(), st.lang_query.trim().is_empty()) {
        (false, true) => 550.0,
        (true, true) => 620.0,
        (false, false) => 260.0,
        (true, false) => 330.0,
    };
    let (pos, _) = pop_pos(st.lang_anchor, w, est_h, st.lang_align_right, screen);
    let anchor = st.lang_anchor;
    let cur = lang_meta(lang).id;
    let mut picked: Option<String> = None;
    let mut switch_group: Option<usize> = None;
    let mut close = false;
    let query_now = st.lang_query.clone();
    let mut recent: Vec<String> = st
        .lang_query
        .is_empty()
        .then(|| {
            let ctx_prefs = code_prefs(ctx);
            ctx_prefs
                .recent
                .iter()
                .filter_map(|r| canonical_lang(r))
                .filter(|id| *id != "plaintext")
                .filter(|id| code_langs().iter().any(|l| l.id == *id))
                .fold(Vec::new(), |mut acc, id| {
                    if !acc.contains(&id.to_string()) {
                        acc.push(id.to_string());
                    }
                    acc
                })
        })
        .unwrap_or_default();
    // 「最近使用」固定一行四列，只展示最近用过的 4 个语言。
    recent.truncate(LANG_GRID_COLS);

    // 搜索结果与自定义项
    let hits: Vec<LangHit> = if st.lang_query.trim().is_empty() {
        Vec::new()
    } else {
        fuzzy_langs(&st.lang_query)
    };
    let custom: Option<String> = if !st.lang_query.trim().is_empty()
        && !hits.iter().any(|h| h.exact)
        && !hits.iter().any(|h| h.lang.id == cur)
    {
        let c = sanitize_custom_lang(&st.lang_query);
        if c != "plaintext" && !code_langs().iter().any(|l| l.id == c) {
            Some(c)
        } else {
            None
        }
    } else {
        None
    };
    let rest: Vec<&'static CodeLang> = if st.lang_query.trim().is_empty() {
        code_langs()
            .iter()
            .filter(|l| !recent.iter().any(|r| r == l.id))
            .collect()
    } else {
        Vec::new()
    };
    // TIOBE 前 16 仅作空查询时的快捷区，不参与键盘索引，也不改变「全部语言」的顺序。
    let hot: Vec<&'static CodeLang> = if st.lang_query.trim().is_empty() {
        HOT_LANGS
            .iter()
            .filter_map(|id| code_langs().iter().find(|l| l.id == *id))
            .collect()
    } else {
        Vec::new()
    };
    // 键盘可选项总数：空查询 = 最近 chips + 其余语言；有查询 = hits + custom。
    let total_items = if st.lang_query.trim().is_empty() {
        recent.len() + rest.len()
    } else {
        hits.len() + usize::from(custom.is_some())
    };
    if total_items == 0 {
        st.lang_active = -1;
    } else if st.lang_active < 0 || st.lang_active as usize >= total_items {
        // 默认选中当前语言；找不到就选第一项。
        let cur_pos = if st.lang_query.trim().is_empty() {
            recent.iter().position(|r| *r == cur).or_else(|| {
                rest.iter()
                    .position(|l| l.id == cur)
                    .map(|i| i + recent.len())
            })
        } else {
            hits.iter().position(|h| h.lang.id == cur)
        };
        st.lang_active = cur_pos.map(|i| i as i32).unwrap_or(0);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
        if total_items > 0 {
            st.lang_active = (st.lang_active + 1).min(total_items as i32 - 1);
        }
    }
    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
        st.lang_active = (st.lang_active - 1).max(0);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        let a = st.lang_active.max(0) as usize;
        if st.lang_query.trim().is_empty() {
            if a < recent.len() {
                picked = Some(recent[a].clone());
            } else if let Some(l) = rest.get(a.saturating_sub(recent.len())) {
                picked = Some(l.id.to_string());
            }
        } else if a < hits.len() {
            picked = Some(hits[a].lang.id.to_string());
        } else if let Some(c) = &custom {
            picked = Some(c.clone());
        }
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }

    let area = egui::Area::new(egui::Id::unique("markd_code_lang_pop"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            pop_frame(&cp).show(ui, |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                // 代码组：语言浮层顶部的分组切换区（对齐网页 `#cbgPick` / `.cbg-pick`）。
                // 顶栏左上角不再保留分组标签，分组切换与增删都在右上角语言按钮上完成。
                if let Some((gitems, gactive)) = group_items
                    && !gitems.is_empty()
                {
                    let p = ui.painter().clone();
                    let chip_font = bold(11.0);
                    let hd_font = bold(9.5);
                    let hd_h = ctx.fonts_mut(|f| f.row_height(&hd_font));
                    let mut totals: HashMap<String, usize> = HashMap::new();
                    for it in gitems {
                        *totals.entry(lang_meta(&it.lang).name).or_insert(0) += 1;
                    }
                    let mut seen: HashMap<String, usize> = HashMap::new();
                    let mut chips: Vec<(usize, String, f32)> = Vec::new();
                    for (i, it) in gitems.iter().enumerate() {
                        let lm = lang_meta(&it.lang);
                        let total = *totals.get(&lm.name).unwrap_or(&1);
                        let n = seen.entry(lm.name.clone()).or_insert(0);
                        *n += 1;
                        let label = if total > 1 {
                            format!("{} {}", lm.name, *n)
                        } else {
                            lm.name.clone()
                        };
                        let shown = fit_label_width(&p, &label, chip_font.clone(), 96.0);
                        let name_w = text_w(&p, &shown, chip_font.clone());
                        let cw = (5.0 + 20.0 + 5.0 + name_w + 9.0).min(w - 24.0);
                        chips.push((i, shown, cw));
                    }
                    let avail = w - 24.0;
                    let mut layout: Vec<(usize, String, f32, f32, f32)> = Vec::new();
                    let mut cx = 0.0_f32;
                    let mut row = 0usize;
                    for (i, label, cw) in chips {
                        if cx > 0.0 && cx + cw > avail {
                            cx = 0.0;
                            row += 1;
                        }
                        layout.push((i, label, cx, row as f32 * 33.0, cw));
                        cx += cw + 5.0;
                    }
                    let rows = row + 1;
                    let chips_h = 1.0 + rows as f32 * 28.0 + (rows - 1) as f32 * 5.0 + 1.0;
                    let block_h = 9.0 + hd_h + 6.0 + chips_h + 9.0;
                    let (block_r, _) =
                        ui.allocate_exact_size(Vec2::new(w, block_h), Sense::hover());
                    p.rect_filled(
                        block_r,
                        egui::CornerRadius {
                            nw: 16,
                            sw: 0,
                            ne: 16,
                            se: 0,
                        },
                        lerp(cp.card, cp.pill, 0.58),
                    );
                    p.line_segment(
                        [
                            Pos2::new(block_r.left(), block_r.bottom() - 0.5),
                            Pos2::new(block_r.right(), block_r.bottom() - 0.5),
                        ],
                        Stroke::new(1.0, cp.line),
                    );
                    let hd_cy = block_r.top() + 9.0 + hd_h * 0.5;
                    paint_ic(
                        &p,
                        Rect::from_center_size(
                            Pos2::new(block_r.left() + 18.5, hd_cy),
                            Vec2::splat(11.0),
                        ),
                        Ic::Group,
                        cp.a,
                    );
                    let title = "代码组";
                    let title_x = block_r.left() + 29.0;
                    let title_w = text_w(&p, title, hd_font.clone());
                    p.text(
                        Pos2::new(title_x, hd_cy),
                        Align2::LEFT_CENTER,
                        title,
                        hd_font.clone(),
                        cp.soft,
                    );
                    p.text(
                        Pos2::new(title_x + title_w + 5.0, hd_cy),
                        Align2::LEFT_CENTER,
                        format!("{} 个分组", gitems.len()),
                        hd_font.clone(),
                        with_alpha(cp.muted, 0.72),
                    );
                    p.text(
                        Pos2::new(block_r.right() - 13.0, hd_cy),
                        Align2::RIGHT_CENTER,
                        "右键语言按钮可增删",
                        hd_font,
                        with_alpha(cp.muted, 0.82),
                    );
                    let chips_top = block_r.top() + 9.0 + hd_h + 6.0 + 1.0;
                    for (i, label, x, y, cw) in layout {
                        let r = Rect::from_min_size(
                            Pos2::new(block_r.left() + 12.0 + x, chips_top + y),
                            Vec2::new(cw, 28.0),
                        );
                        let cid = ui.make_persistent_id(("cbg_pick_chip", idx, i));
                        let resp = ui.interact(r, cid, Sense::click());
                        let ht = ctx.animate_bool_with_time(cid.with("h"), resp.hovered(), 0.16);
                        let down = resp.is_pointer_button_down_on();
                        let on = i == gactive;
                        let dr = if down {
                            r.shrink(0.5)
                        } else if ht > 0.0 && !on {
                            r.translate(Vec2::new(0.0, -1.0 * ht))
                        } else {
                            r
                        };
                        let radius = egui::CornerRadius::same(8);
                        if on || ht > 0.01 {
                            let alpha = if on { 0.42 } else { 0.42 * ht };
                            p.add(
                                egui::epaint::Shadow {
                                    offset: [0, 5],
                                    blur: 12,
                                    spread: 0,
                                    color: Color32::from_rgba_unmultiplied(
                                        40,
                                        50,
                                        100,
                                        (alpha * 255.0) as u8,
                                    ),
                                }
                                .as_shape(dr.shrink(7.0), 3.0),
                            );
                        }
                        if on {
                            p.rect_stroke(
                                dr.expand(2.0),
                                egui::CornerRadius::same(10),
                                Stroke::new(2.0, c_alpha(cp.a, 0.10)),
                                StrokeKind::Inside,
                            );
                        }
                        let fill = if on {
                            cp.card
                        } else if ht > 0.001 || down {
                            lerp(cp.card, cp.hover, if down { ht.max(0.75) } else { ht })
                        } else {
                            cp.card
                        };
                        let hover_border = lerp(cp.line, c_alpha(cp.a, 0.24), 0.55);
                        let border = if on {
                            lerp(cp.line, c_alpha(cp.a, 0.40), 0.55)
                        } else {
                            lerp(cp.line, hover_border, ht)
                        };
                        p.rect_filled(dr, radius, fill);
                        p.rect_stroke(dr, radius, Stroke::new(1.0, border), StrokeKind::Inside);
                        let lm = lang_meta(&gitems[i].lang);
                        let ic_r = Rect::from_min_size(
                            Pos2::new(dr.left() + 5.0, dr.center().y - 10.0),
                            Vec2::splat(20.0),
                        );
                        paint_lang_badge(
                            ctx,
                            &p,
                            ic_r,
                            &lm.id,
                            &lm.id,
                            chip_badge_style(cp.dark, on || ht > 0.5),
                        );
                        p.text(
                            Pos2::new(ic_r.right() + 5.0, dr.center().y),
                            Align2::LEFT_CENTER,
                            &label,
                            chip_font.clone(),
                            if on {
                                cp.ink
                            } else {
                                lerp(cp.soft, cp.ink, ht)
                            },
                        );
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            switch_group = Some(i);
                            close = true;
                        }
                    }
                }
                // 搜索行
                let (search_r, _) = ui.allocate_exact_size(Vec2::new(w, 43.0), Sense::hover());
                let p = ui.painter().clone();
                p.rect_filled(
                    search_r,
                    egui::CornerRadius {
                        nw: 16,
                        sw: 0,
                        ne: 16,
                        se: 0,
                    },
                    lerp(cp.pill, cp.card, 0.45),
                );
                p.line_segment(
                    [
                        Pos2::new(search_r.left(), search_r.bottom() - 0.5),
                        Pos2::new(search_r.right(), search_r.bottom() - 0.5),
                    ],
                    Stroke::new(1.0, cp.line),
                );
                paint_ic(
                    &p,
                    Rect::from_center_size(
                        Pos2::new(search_r.left() + 19.0, search_r.center().y),
                        Vec2::splat(14.0),
                    ),
                    Ic::Search,
                    cp.muted,
                );
                let edit_rect = Rect::from_min_max(
                    Pos2::new(search_r.left() + 32.0, search_r.top() + 7.0),
                    Pos2::new(search_r.right() - 46.0, search_r.bottom() - 6.0),
                );
                let mut changed = false;
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(edit_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        let out = egui::TextEdit::singleline(&mut st.lang_query)
                            .id(egui::Id::unique(("cb_lang_search", idx)))
                            .frame(egui::Frame::NONE)
                            .desired_width(edit_rect.width())
                            .font(prop(12.0))
                            .text_color(cp.ink)
                            .hint_text(
                                egui::RichText::new("搜索语言，如 py、c++、rs…")
                                    .color(cp.muted)
                                    .size(12.0),
                            )
                            .show(ui);
                        if st.lang_focus {
                            out.response.request_focus();
                            if out.response.has_focus() {
                                st.lang_focus = false;
                            }
                        }
                        changed = out.response.changed();
                    },
                );
                if changed {
                    st.lang_active = -1;
                }
                let kbd = Rect::from_min_size(
                    Pos2::new(search_r.right() - 12.0 - 26.0, search_r.center().y - 9.0),
                    Vec2::new(26.0, 18.0),
                );
                p.rect_filled(kbd, egui::CornerRadius::same(5), cp.card);
                p.rect_stroke(
                    kbd,
                    egui::CornerRadius::same(5),
                    Stroke::new(1.0, cp.line_strong),
                    StrokeKind::Inside,
                );
                p.text(
                    kbd.center(),
                    Align2::CENTER_CENTER,
                    "Esc",
                    bold(9.0),
                    cp.muted,
                );

                // 列表主体（带垂直滚动）
                let mut body_h = 0.0;
                if st.lang_query.trim().is_empty() {
                    // 1) 最近使用：固定一行四列，只放最近用过的 4 个
                    lang_section_header(
                        ui,
                        &cp,
                        Ic::Clock,
                        "最近使用",
                        &format!("{} / {}", recent.len(), LANG_GRID_COLS),
                    );
                    body_h += 26.0;
                    if !recent.is_empty() {
                        let grid_h = lang_grid_height(recent.len());
                        let (grid_r, _) =
                            ui.allocate_exact_size(Vec2::new(w, grid_h), Sense::hover());
                        for (i, id) in recent.iter().enumerate() {
                            let lm = lang_meta(id);
                            let r = lang_grid_rect(grid_r.min, w, i);
                            if lang_grid_tile(
                                ui,
                                ctx,
                                &cp,
                                r,
                                id,
                                &lm.name,
                                *id == cur,
                                st.lang_active == i as i32,
                                ("recent", idx, id),
                            ) {
                                picked = Some(id.clone());
                            }
                        }
                        body_h += grid_h;
                    }
                    // 2) 全球热门语言：TIOBE 前 16，4×4 网格
                    lang_section_header(
                        ui,
                        &cp,
                        Ic::Sparkle,
                        "全球热门语言",
                        &format!("Top {}", hot.len()),
                    );
                    body_h += 26.0;
                    if !hot.is_empty() {
                        let grid_h = lang_grid_height(hot.len());
                        let (grid_r, _) =
                            ui.allocate_exact_size(Vec2::new(w, grid_h), Sense::hover());
                        for (i, l) in hot.iter().enumerate() {
                            let r = lang_grid_rect(grid_r.min, w, i);
                            if lang_grid_tile(
                                ui,
                                ctx,
                                &cp,
                                r,
                                l.id,
                                l.name,
                                l.id == cur,
                                false,
                                ("hot", idx, i),
                            ) {
                                picked = Some(l.id.to_string());
                            }
                        }
                        body_h += grid_h;
                    }
                    // 3) 全部语言：保持原有顺序
                    lang_section_header(ui, &cp, Ic::Globe, "全部语言", &format!("{}", rest.len()));
                    body_h += 26.0;
                    let list_h = (rest.len() as f32 * 34.0 + 10.0).min(170.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("cb_lang_rest", idx))
                        .max_height(list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (i, l) in rest.iter().enumerate() {
                                let idx_item = recent.len() + i;
                                if lang_option_row(
                                    ui,
                                    &cp,
                                    l.id,
                                    l.name,
                                    l.ic,
                                    l.id == cur,
                                    st.lang_active == idx_item as i32,
                                    ("rest", idx, i),
                                ) {
                                    picked = Some(l.id.to_string());
                                }
                            }
                        });
                    body_h += list_h;
                } else {
                    let (sect, _) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
                    let p = ui.painter().clone();
                    paint_ic(
                        &p,
                        Rect::from_center_size(
                            Pos2::new(sect.left() + 18.0, sect.center().y),
                            Vec2::splat(11.0),
                        ),
                        Ic::Search,
                        cp.muted,
                    );
                    p.text(
                        Pos2::new(sect.left() + 28.0, sect.center().y),
                        Align2::LEFT_CENTER,
                        "搜索结果",
                        bold(9.5),
                        cp.muted,
                    );
                    p.text(
                        Pos2::new(sect.right() - 12.0, sect.center().y),
                        Align2::RIGHT_CENTER,
                        format!("{}", hits.len()),
                        bold(9.5),
                        c_alpha(cp.muted, 0.72),
                    );
                    body_h += 26.0;
                    let rows = hits.len() + usize::from(custom.is_some());
                    let list_h = ((rows as f32 * 34.0).max(40.0) + 8.0).min(265.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("cb_lang_hits", idx))
                        .max_height(list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if hits.is_empty() && custom.is_none() {
                                let (r, _) = ui
                                    .allocate_exact_size(Vec2::new(w - 12.0, 44.0), Sense::hover());
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    "没有匹配的内置语言",
                                    prop(10.5),
                                    cp.muted,
                                );
                            }
                            for (i, h) in hits.iter().enumerate() {
                                if lang_option_row(
                                    ui,
                                    &cp,
                                    h.lang.id,
                                    h.lang.name,
                                    h.lang.ic,
                                    h.lang.id == cur,
                                    st.lang_active == i as i32,
                                    ("hit", idx, i),
                                ) {
                                    picked = Some(h.lang.id.to_string());
                                }
                            }
                            if let Some(c) = &custom {
                                let i = hits.len();
                                let (r, _) = ui
                                    .allocate_exact_size(Vec2::new(w - 12.0, 34.0), Sense::hover());
                                let resp = ui.interact(
                                    r,
                                    egui::Id::unique(("cb_lang_custom", idx)),
                                    Sense::click(),
                                );
                                let active = st.lang_active == i as i32;
                                let p = ui.painter();
                                if active || resp.hovered() {
                                    p.rect_filled(r, egui::CornerRadius::same(9), cp.hover);
                                }
                                let ic_r = Rect::from_min_size(
                                    r.min + Vec2::new(8.0, 6.0),
                                    Vec2::splat(22.0),
                                );
                                gradient_square(p, ic_r, 7, cp.a, cp.a2);
                                p.text(
                                    ic_r.center(),
                                    Align2::CENTER_CENTER,
                                    "+",
                                    bold(10.0),
                                    Color32::WHITE,
                                );
                                let label = format!(
                                    "使用自定义语言 “{}”",
                                    query_now.trim().chars().take(24).collect::<String>()
                                );
                                p.text(
                                    Pos2::new(ic_r.right() + 8.0, r.center().y),
                                    Align2::LEFT_CENTER,
                                    &label,
                                    bold(11.5),
                                    cp.soft,
                                );
                                p.text(
                                    Pos2::new(r.right() - 8.0, r.center().y),
                                    Align2::RIGHT_CENTER,
                                    "custom",
                                    mono(9.5),
                                    cp.muted,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    picked = Some(c.clone());
                                }
                            }
                        });
                    body_h += list_h;
                }

                // 底部状态栏
                let (foot, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
                let p = ui.painter().clone();
                p.rect_filled(
                    foot,
                    egui::CornerRadius {
                        nw: 0,
                        sw: 16,
                        ne: 0,
                        se: 16,
                    },
                    lerp(cp.pill, cp.card, 0.48),
                );
                p.line_segment(
                    [
                        Pos2::new(foot.left(), foot.top() + 0.5),
                        Pos2::new(foot.right(), foot.top() + 0.5),
                    ],
                    Stroke::new(1.0, cp.line),
                );
                p.text(
                    Pos2::new(foot.left() + 12.0, foot.center().y),
                    Align2::LEFT_CENTER,
                    "↑ ↓ 选择 · Enter 确认",
                    bold(9.5),
                    cp.muted,
                );
                let foot_right = if st.lang_query.trim().is_empty() {
                    format!("{} 种语言 · 模糊搜索", code_langs().len())
                } else if hits.is_empty() && custom.is_none() {
                    "无匹配 · Enter 确认".to_string()
                } else {
                    format!(
                        "{} 个匹配 · Enter 确认",
                        hits.len() + usize::from(custom.is_some())
                    )
                };
                p.text(
                    Pos2::new(foot.right() - 12.0, foot.center().y),
                    Align2::RIGHT_CENTER,
                    foot_right,
                    bold(9.5),
                    cp.muted,
                );
                let _ = body_h;
            });
        });
    if outside_click(ctx, area.response.rect, anchor) {
        close = true;
    }
    let lang = if let Some(id) = picked {
        close = true;
        Some(id)
    } else {
        None
    };
    if close {
        close_lang(st);
        ctx.request_repaint();
    } else if st.lang_focus {
        ctx.request_repaint();
    }
    LangPopOut { lang, switch_group }
}

const LANG_POP_W: f32 = 368.0;
/// 最近使用与全球热门都按 4 列铺满弹窗。
const LANG_GRID_COLS: usize = 4;
const LANG_TILE_H: f32 = 40.0;
const LANG_TILE_GAP_X: f32 = 6.0;
const LANG_TILE_GAP_Y: f32 = 5.0;
const LANG_GRID_PAD_X: f32 = 8.0;
const LANG_GRID_PAD_TOP: f32 = 2.0;
const LANG_GRID_PAD_BOTTOM: f32 = 4.0;

fn lang_grid_rows(n: usize) -> usize {
    if n == 0 {
        0
    } else {
        n.div_ceil(LANG_GRID_COLS)
    }
}

fn lang_grid_height(n: usize) -> f32 {
    let rows = lang_grid_rows(n);
    if rows == 0 {
        return 0.0;
    }
    LANG_GRID_PAD_TOP
        + rows as f32 * LANG_TILE_H
        + (rows - 1) as f32 * LANG_TILE_GAP_Y
        + LANG_GRID_PAD_BOTTOM
}

/// 4 列网格中第 `i` 个语言卡片的矩形（相对网格区域左上角）。
fn lang_grid_rect(origin: Pos2, w: f32, i: usize) -> Rect {
    let col = i % LANG_GRID_COLS;
    let row = i / LANG_GRID_COLS;
    let cell_w = (w - LANG_GRID_PAD_X * 2.0 - LANG_TILE_GAP_X * (LANG_GRID_COLS as f32 - 1.0))
        / LANG_GRID_COLS as f32;
    let x = origin.x + LANG_GRID_PAD_X + col as f32 * (cell_w + LANG_TILE_GAP_X);
    let y = origin.y + LANG_GRID_PAD_TOP + row as f32 * (LANG_TILE_H + LANG_TILE_GAP_Y);
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_w, LANG_TILE_H))
}

fn lang_section_header(ui: &mut egui::Ui, cp: &CP, icon: Ic, title: &str, count: &str) {
    let w = ui.available_width();
    let (sect, _) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
    let p = ui.painter();
    paint_ic(
        p,
        Rect::from_center_size(
            Pos2::new(sect.left() + 18.0, sect.center().y),
            Vec2::splat(11.0),
        ),
        icon,
        cp.muted,
    );
    p.text(
        Pos2::new(sect.left() + 28.0, sect.center().y),
        Align2::LEFT_CENTER,
        title,
        bold(9.5),
        cp.muted,
    );
    p.text(
        Pos2::new(sect.right() - 12.0, sect.center().y),
        Align2::RIGHT_CENTER,
        count,
        bold(9.5),
        c_alpha(cp.muted, 0.72),
    );
}

/// 语言弹窗里的四列网格卡片：上半部品牌图标、下半部语言名（全部英文，过宽才截断）。
#[allow(clippy::too_many_arguments)]
fn lang_grid_tile(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    cp: &CP,
    r: Rect,
    id: &str,
    name: &str,
    cur: bool,
    active: bool,
    salt: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let resp = ui.interact(
        r,
        ui.make_persistent_id(("cb_lang_tile", salt)),
        Sense::click(),
    );
    let ht = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.14);
    let p = ui.painter();
    let radius = egui::CornerRadius::same(9);
    let bg = if active || cur {
        cp.a_soft
    } else if ht > 0.001 {
        lerp(cp.card, cp.hover, ht)
    } else {
        lerp(cp.card, cp.pill, 0.45)
    };
    let border = if active || cur {
        c_alpha(cp.a, 0.34)
    } else {
        lerp(cp.line, c_alpha(cp.a, 0.24), ht)
    };
    p.rect_filled(r, radius, bg);
    p.rect_stroke(r, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    let ic_r = Rect::from_center_size(Pos2::new(r.center().x, r.top() + 14.0), Vec2::splat(18.0));
    paint_lang_badge(
        ctx,
        p,
        ic_r,
        id,
        id,
        chip_badge_style(cp.dark, cur || active || ht > 0.5),
    );
    let font = bold(9.5);
    let shown = fit_label_width(p, name, font.clone(), r.width() - 6.0);
    p.text(
        Pos2::new(r.center().x, r.bottom() - 10.5),
        Align2::CENTER_CENTER,
        &shown,
        font,
        if cur { cp.a } else { cp.ink },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn lang_option_row(
    ui: &mut egui::Ui,
    cp: &CP,
    id: &str,
    name: &str,
    ic: &str,
    cur: bool,
    active: bool,
    salt: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let resp = ui.interact(
        r,
        ui.make_persistent_id(("cb_lang_opt", salt)),
        Sense::click(),
    );
    let p: &egui::Painter = ui.painter();
    if cur {
        p.rect_filled(r, egui::CornerRadius::same(9), cp.a_soft);
    } else if active || resp.hovered() {
        p.rect_filled(r, egui::CornerRadius::same(9), cp.hover);
    }
    let ic_r = Rect::from_min_size(r.min + Vec2::new(6.0, 6.0), Vec2::splat(22.0));
    let _ = ic; // 旧的两字母缩写仅保留字段兼容，实际绘制走 devicon 图标。
    paint_lang_badge(
        ui.ctx(),
        p,
        ic_r,
        id,
        id,
        row_badge_style(cp.dark, cur || active || resp.hovered()),
    );
    p.text(
        Pos2::new(ic_r.right() + 8.0, r.center().y),
        Align2::LEFT_CENTER,
        name,
        bold(11.5),
        if cur { cp.a } else { cp.ink },
    );
    // id 徽标
    let id_w = text_w(p, id, mono(9.5)) + 10.0;
    let id_r = Rect::from_min_size(
        Pos2::new(r.right() - 26.0 - id_w, r.center().y - 8.0),
        Vec2::new(id_w, 16.0),
    );
    p.rect_filled(id_r, egui::CornerRadius::same(5), c_alpha(cp.pill, 0.75));
    p.text(
        id_r.center(),
        Align2::CENTER_CENTER,
        id,
        mono(9.5),
        cp.muted,
    );
    if cur {
        paint_ic(
            p,
            Rect::from_center_size(Pos2::new(r.right() - 14.0, r.center().y), Vec2::splat(13.0)),
            Ic::Check,
            cp.a,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

// ---------------------------------------------------------------------------
// 行号 gutter（含断点 / 书签预留边距）
// ---------------------------------------------------------------------------

/// 代码块 / 代码组行号栏宽度（含断点 / 书签位）。原 58pt 过宽，收紧为一半。
pub const CODE_GUTTER_W: f32 = 29.0;

/// 行号栏右缘的主题色分隔竖线。隐藏行号时行号栏的底色、行号和断点圆点不画，
/// 但这条竖线与固定 `CODE_GUTTER_W` 占位一起保留，避免代码区与空栏位失去分界。
pub fn paint_code_gutter_divider(p: &egui::Painter, theme: &Theme, body: Rect) {
    let cp = pal(theme.kind.is_dark());
    let x = body.left() + CODE_GUTTER_W - 0.5;
    p.line_segment(
        [Pos2::new(x, body.top()), Pos2::new(x, body.bottom())],
        Stroke::new(1.0, cp.gutter_line),
    );
}

/// 画行号栏并处理左侧圆点点击。`body` 是代码正文矩形（不含功能栏）。
/// 返回点击的行号（1 起），由调用方上报 `ToggleCodeMark`。
pub fn paint_code_gutter(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    theme: &Theme,
    idx: usize,
    lines: usize,
    body: Rect,
    line_h: f32,
    marks: &[usize],
    actions: &mut Vec<Action>,
) -> bool {
    let cp = pal(theme.kind.is_dark());
    let w = CODE_GUTTER_W;
    let g = Rect::from_min_max(
        Pos2::new(body.left(), body.top()),
        Pos2::new(body.left() + w, body.bottom()),
    );
    p.rect_filled(g, egui::CornerRadius::same(0), cp.gutter);
    let mut clicked = false;
    for i in 0..lines {
        let y0 = body.top() + i as f32 * line_h;
        if y0 > ui.clip_rect().bottom() || y0 + line_h < ui.clip_rect().top() {
            continue;
        }
        let row = Rect::from_min_size(Pos2::new(g.left(), y0), Vec2::new(w, line_h));
        let hovered = ui.rect_contains_pointer(row);
        if hovered {
            p.rect_filled(row, egui::CornerRadius::same(0), c_alpha(cp.a, 0.04));
        }
        let line_no = i + 1;
        let marked = marks.contains(&line_no);
        let rail = Rect::from_min_size(Pos2::new(g.left(), y0), Vec2::new(11.0, line_h));
        let rail_resp = ui.interact(
            rail,
            ui.make_persistent_id(("cb_ln_rail", idx, line_no)),
            Sense::click(),
        );
        let cy = y0 + line_h * 0.5;
        let dot_x = g.left() + 5.5;
        if rail_resp.hovered() {
            rail_resp
                .clone()
                .on_hover_text(format!("第 {} 行 · 断点 / 书签位", line_no));
        }
        if marked {
            p.circle_filled(Pos2::new(dot_x, cy), 2.4, cp.a);
            p.circle_stroke(
                Pos2::new(dot_x, cy),
                4.0,
                Stroke::new(1.2, c_alpha(cp.a, 0.28)),
            );
        } else if rail_resp.hovered() {
            p.circle_filled(Pos2::new(dot_x, cy), 2.0, c_alpha(cp.a, 0.46));
        }
        // 行号与右侧分隔竖线之间留出一点呼吸间距，避免数字紧贴竖线。
        p.text(
            Pos2::new(g.right() - 6.0, cy),
            Align2::RIGHT_CENTER,
            line_no.to_string(),
            mono(10.5),
            if marked { cp.soft } else { cp.muted },
        );
        if rail_resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            actions.push(Action::ToggleCodeMark(idx, line_no));
            clicked = true;
        }
    }
    // 主题色分隔竖线最后画，避免被行悬停底色或断点圆点压淡；
    // 位置贴住行号栏右缘，正对代码首字母之前的留白边界。
    paint_code_gutter_divider(p, theme, g);
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 单行代码块编辑态：右上角四按钮操作盒必须与左侧语言按钮同顶边、同高、同中心，
    /// 按钮完整落在操作盒内（不再比语言按钮高出一截）。
    #[test]
    fn short_code_act_box_aligns_with_corner_lang_button() {
        let ctx = egui::Context::default();
        let shell = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(460.0, 54.0));
        let mut last = None;
        // 推进几帧让单行语言按钮的 short 动画收敛到并排位置。
        for step in 0..12 {
            let mut sampled = None;
            let mut frame_out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
                    time: Some(step as f64 * 0.1),
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let p = ui.painter().clone();
                        let g = code_float_geom(ui, &p, 7, "python", "ffff", false, true, shell);
                        sampled = Some((g.act_box, g.lang_rect, g.copy_r));
                    });
                },
            );
            frame_out.textures_delta.clear();
            last = sampled;
        }
        let (act, lang, copy) = last.expect("应渲染出悬浮几何");
        assert!(
            (act.top() - lang.top()).abs() <= 0.01,
            "操作盒应与语言按钮同顶边（操作盒 {:?}，语言 {:?}）",
            act,
            lang
        );
        assert!(
            (act.height() - lang.height()).abs() <= 0.01,
            "操作盒应与语言按钮同高（操作盒 {:.2}，语言 {:.2}）",
            act.height(),
            lang.height()
        );
        assert!(
            (act.center().y - lang.center().y).abs() <= 0.01,
            "操作盒应与语言按钮中心水平"
        );
        assert!(
            (act.top() - (shell.top() + CODE_SHELL_PAD)).abs() <= 0.01,
            "操作盒顶边应贴齐内层编辑区顶边框：act={act:?} shell={shell:?}"
        );
        assert!(
            (act.right() - (shell.right() - CODE_SHELL_PAD)).abs() <= 0.01,
            "操作盒右边应贴齐内层编辑区右边框：act={act:?} shell={shell:?}"
        );
        assert_eq!(act.height(), CORNER_LANG_H, "操作盒与语言按钮同高且已收紧");
        assert!(
            copy.top() >= act.top() + 1.0 && copy.bottom() <= act.bottom() - 1.0,
            "复制按钮应完整落在操作盒内并保留上下呼吸（按钮 {:?}，操作盒 {:?}）",
            copy,
            act
        );
    }

    /// 一至三行代码语言按钮与操作盒同排；超过三行（第四行起）才平滑转移到右下角，
    /// 且多行时语言按钮右边严格贴齐内层编辑区右边框。
    #[test]
    fn lang_button_stays_inline_through_three_lines_then_docks_to_inner_right() {
        let shell = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(460.0, 96.0));
        let settle = |code: &str| -> CodeFloatGeom {
            let ctx = egui::Context::default();
            let mut last = None;
            for step in 0..12 {
                let mut sampled = None;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            egui::vec2(800.0, 600.0),
                        )),
                        time: Some(step as f64 * 0.1),
                        ..Default::default()
                    },
                    |root| {
                        egui::CentralPanel::default().show(root, |ui| {
                            let p = ui.painter().clone();
                            sampled = Some(code_float_geom(
                                ui, &p, 9, "python", code, false, true, shell,
                            ));
                        });
                    },
                );
                out.textures_delta.clear();
                last = sampled;
            }
            last.expect("应渲染出悬浮几何")
        };

        for code in ["x", "x\ny", "x\ny\nz"] {
            let g = settle(code);
            assert!(g.short, "不超过三行应保持同排：{code:?}");
            assert!((g.act_box.top() - g.lang_rect.top()).abs() <= 0.01);
            assert!((g.act_box.center().y - g.lang_rect.center().y).abs() <= 0.01);
            assert!(
                g.lang_rect.right() < g.act_box.left(),
                "语言按钮应在操作盒左侧同一行：{code:?} lang={:?} act={:?}",
                g.lang_rect,
                g.act_box
            );
        }

        let four = settle("x\ny\nz\nw");
        assert!(!four.short, "超过三行应转移到右下角");
        assert!(
            (four.lang_rect.right() - (shell.right() - CODE_SHELL_PAD)).abs() <= 0.01,
            "多行语言按钮右边应贴齐内层编辑区右边框：lang={:?}",
            four.lang_rect
        );
        assert!(
            four.lang_rect.center().y > four.act_box.center().y + 8.0,
            "第四行起语言按钮应低于操作盒"
        );
        assert!(
            (four.lang_rect.bottom() - (shell.bottom() - CODE_SHELL_PAD)).abs() <= 0.01,
            "多行语言按钮底边应贴齐内层编辑区底边框：lang={:?}",
            four.lang_rect
        );
    }

    /// 语言搜索浮层的每组网格必须恰好 4 列、等宽铺满弹窗内宽，16 个热门语言排成 4 行。
    #[test]
    fn lang_grid_fits_exactly_four_columns_within_popup_width() {
        let rects: Vec<Rect> = (0..16)
            .map(|i| lang_grid_rect(Pos2::ZERO, LANG_POP_W, i))
            .collect();
        assert_eq!(rects.len(), 16);
        assert!((rects[0].left() - LANG_GRID_PAD_X).abs() <= 0.01);
        for row in 0..4 {
            let base = row * 4;
            for col in 1..4 {
                let cur = rects[base + col];
                let prev = rects[base + col - 1];
                assert!(
                    (cur.top() - prev.top()).abs() <= 0.01,
                    "同一行卡片应顶边对齐"
                );
                assert!((cur.width() - prev.width()).abs() <= 0.01, "四列应等宽");
                assert!(cur.left() > prev.right(), "同排卡片不应重叠");
            }
            assert!(
                (rects[base + 3].right() - (LANG_POP_W - LANG_GRID_PAD_X)).abs() <= 0.01,
                "每行第 4 张卡片右缘应贴齐弹窗内边距"
            );
        }
        for i in 0..4 {
            assert!(
                rects[i + 4].top() > rects[i].bottom(),
                "第 5 项应换到下一行"
            );
        }
        assert!(
            rects
                .iter()
                .all(|r| r.left() >= 0.0 && r.right() <= LANG_POP_W)
        );
        assert!(
            (lang_grid_height(16)
                - (LANG_GRID_PAD_TOP
                    + 4.0 * LANG_TILE_H
                    + 3.0 * LANG_TILE_GAP_Y
                    + LANG_GRID_PAD_BOTTOM))
                .abs()
                <= 0.01
        );
    }

    /// 行号栏与代码区之间必须有一条清晰可见的主题色竖线，位置贴住行号栏右缘。
    #[test]
    fn gutter_divider_draws_visible_theme_accent_line() {
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 300.0));
        let body = Rect::from_min_size(
            Pos2::new(100.0, 100.0),
            Vec2::new(CODE_GUTTER_W, 90.0),
        );
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let p = ui.painter().clone();
                    let mut actions = Vec::new();
                    let _ = paint_code_gutter(
                        ui,
                        &p,
                        &theme,
                        0,
                        3,
                        body,
                        30.0,
                        &[],
                        &mut actions,
                    );
                });
            },
        );
        out.textures_delta.clear();
        fn find_line(shape: &egui::Shape, want_x: f32) -> Option<egui::Stroke> {
            match shape {
                egui::Shape::LineSegment { points, stroke }
                    if (points[0].x - want_x).abs() < 0.75
                        && (points[1].x - want_x).abs() < 0.75
                        && (points[0].y - points[1].y).abs() > 20.0 =>
                {
                    Some(*stroke)
                }
                egui::Shape::Vec(v) => v.iter().find_map(|s| find_line(s, want_x)),
                _ => None,
            }
        }
        let want_x = body.right() - 0.5;
        let stroke = out
            .shapes
            .iter()
            .find_map(|cs| find_line(&cs.shape, want_x))
            .expect("行号栏右缘应画出一条贯通的分隔竖线");
        let cp = pal(false);
        assert_eq!(stroke.color, cp.gutter_line, "分隔线应使用主题强调色");
        assert!(
            stroke.color.a() >= 70,
            "分隔线不透明度应足够可见，实际 {}",
            stroke.color.a()
        );
        assert!(
            stroke.color.b() > stroke.color.r(),
            "浅色主题的分隔线应呈主题靛紫色，而不是灰色：{:?}",
            stroke.color
        );
        assert!(stroke.width >= 1.0);
    }
}
