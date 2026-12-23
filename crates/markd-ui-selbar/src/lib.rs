//! 选中文字后的轻量快捷工具栏（`selbar`）。
//!
//! 视觉与交互按参考网页 `.selbar` 1:1 复刻：胶囊玻璃底、14px 圆角、
//! 底部小三角箭头、10 个「图标 + 文字」按钮、悬停提示、字体颜色 / 高亮
//! 两个弹出调色板。组件只负责画界面与收集动作，真正的格式化仍由
//! `markd-ui` 映射到现有编辑器命令。

use egui::{
    Align2, Color32, FontId, Id, Key, Order, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};

/// 字体颜色可选值（与参考网页 `SB_TEXT_COLORS` 一致）。
pub const TEXT_COLORS: [([u8; 3], &str); 6] = [
    ([0x1f, 0x29, 0x37], "墨黑"),
    ([0x4f, 0x46, 0xe5], "靛紫"),
    ([0x25, 0x63, 0xeb], "湖蓝"),
    ([0x05, 0x96, 0x69], "松绿"),
    ([0xd9, 0x77, 0x06], "琥珀"),
    ([0xe1, 0x1d, 0x48], "玫瑰"),
];

/// 高亮颜色可选值（与参考网页 `SB_MARK_COLORS` 一致）。
pub const MARK_COLORS: [([u8; 3], &str); 5] = [
    ([0xfd, 0xe6, 0x8a], "柠檬黄"),
    ([0xbb, 0xf7, 0xd0], "薄荷绿"),
    ([0xba, 0xe6, 0xfd], "天空蓝"),
    ([0xdd, 0xd6, 0xfe], "薰衣草"),
    ([0xfe, 0xcd, 0xd3], "樱花粉"),
];

pub const DEFAULT_TEXT_COLOR: [u8; 3] = [0x63, 0x66, 0xf1];
pub const DEFAULT_MARK_COLOR: [u8; 3] = [0xfd, 0xe6, 0x8a];

/// 快捷栏产生的动作，由上层映射到现有的编辑器命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Bold,
    Italic,
    Underline,
    Strike,
    InlineCode,
    OrderedList,
    UnorderedList,
    CodeBlock,
    TextColor([u8; 3]),
    Highlight([u8; 3]),
    ClearHighlight,
}

/// 当前选区上已有的格式，用于按钮高亮态（`.on`）与色条颜色。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveFormats {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub inline_code: bool,
    pub ordered_list: bool,
    pub unordered_list: bool,
    pub code_block: bool,
    pub text_color: Option<[u8; 3]>,
    pub highlight_color: Option<[u8; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Color,
    Highlight,
}

/// 主题配色（由 `markd-ui` 从当前主题推导后传入，组件自身不认识主题类型）。
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub primary: Color32,
    pub primary_soft: Color32,
    pub bg: Color32,
    pub border: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub hover_bg: Color32,
    pub on_bg: Color32,
    pub on_border: Color32,
    pub menu_bg: Color32,
    pub menu_border: Color32,
    pub sep: Color32,
    pub tooltip_bg: Color32,
    pub tooltip_ink: Color32,
    pub shadow: Color32,
    pub dark: bool,
}

/// 快捷栏持久状态（调色板是否打开、点击外部后是否暂时隐藏等）。
#[derive(Default)]
pub struct State {
    pub palette: Option<Palette>,
    /// 点击工具栏外部 / 滚动 / Esc 后暂时收起，直到选区发生变化。
    pub dismissed: bool,
    /// 上一帧工具栏矩形，供编辑区避开点击命中。
    pub last_bar_rect: Option<Rect>,
    /// 上一帧调色板矩形。
    pub last_pal_rect: Option<Rect>,
    /// 最近一次成功绘制时的选区签名，用来判断选区是否变化。
    pub last_sig: Option<(Option<(usize, usize, usize, usize)>, Option<(usize, usize, usize)>)>,
}

impl State {
    pub fn close_palette(&mut self) {
        self.palette = None;
    }
}

struct Btn {
    label: &'static str,
    tip: &'static str,
    icon: Icon,
    swatch: Option<[u8; 3]>,
    caret: bool,
    palette: Option<Palette>,
    action: Option<Action>,
    on: bool,
}

#[derive(Clone, Copy)]
enum Icon {
    Bold,
    Italic,
    Underline,
    Strike,
    InlineCode,
    Ol,
    Ul,
    CodeBlock,
    Color,
    Highlight,
}

fn btn_width(label: &str) -> f32 {
    (label.chars().count() as f32 * 10.0 + 10.0).max(40.0)
}

/// 画快捷栏。返回本帧用户点击产生的动作。
///
/// `anchor` 是选区锚点矩形（屏幕坐标），工具栏默认悬在它上方；上方空间不足时
/// 翻到下方并让箭头朝上，与参考网页一致。
pub fn show(
    ctx: &egui::Context,
    state: &mut State,
    anchor: Rect,
    active: ActiveFormats,
    style: &Style,
) -> Option<Action> {
    let vis_id = Id::unique("markd_selbar_visible");
    let visible = !state.dismissed;
    let t = ctx.animate_bool_with_time(vis_id, visible, 0.16);
    if !visible || t <= 0.001 {
        state.last_bar_rect = None;
        state.last_pal_rect = None;
        if state.dismissed {
            state.palette = None;
        }
        return None;
    }
    // 每次重新出现都从 0 渐入（animate_bool 的存储值在收起期间已被推回 0）。
    let alpha = t.clamp(0.0, 1.0);

    let buttons: Vec<Btn> = vec![
        Btn {
            label: "加粗",
            tip: "加粗 · ⌘B",
            icon: Icon::Bold,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::Bold),
            on: active.bold,
        },
        Btn {
            label: "斜体",
            tip: "斜体 · ⌘I",
            icon: Icon::Italic,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::Italic),
            on: active.italic,
        },
        Btn {
            label: "下划线",
            tip: "下划线 · ⌘U",
            icon: Icon::Underline,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::Underline),
            on: active.underline,
        },
        Btn {
            label: "删除线",
            tip: "删除线",
            icon: Icon::Strike,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::Strike),
            on: active.strike,
        },
        Btn {
            label: "行内代码",
            tip: "行内代码",
            icon: Icon::InlineCode,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::InlineCode),
            on: active.inline_code,
        },
        Btn {
            label: "有序列表",
            tip: "有序列表",
            icon: Icon::Ol,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::OrderedList),
            on: active.ordered_list,
        },
        Btn {
            label: "无序列表",
            tip: "无序列表",
            icon: Icon::Ul,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::UnorderedList),
            on: active.unordered_list,
        },
        Btn {
            label: "代码块",
            tip: "代码块",
            icon: Icon::CodeBlock,
            swatch: None,
            caret: false,
            palette: None,
            action: Some(Action::CodeBlock),
            on: active.code_block,
        },
        Btn {
            label: "字体颜色",
            tip: "字体颜色",
            icon: Icon::Color,
            swatch: Some(active.text_color.unwrap_or(DEFAULT_TEXT_COLOR)),
            caret: true,
            palette: Some(Palette::Color),
            action: None,
            on: active.text_color.is_some(),
        },
        Btn {
            label: "高亮",
            tip: "高亮",
            icon: Icon::Highlight,
            swatch: Some(active.highlight_color.unwrap_or(DEFAULT_MARK_COLOR)),
            caret: true,
            palette: Some(Palette::Highlight),
            action: None,
            on: active.highlight_color.is_some(),
        },
    ];

    // 布局：左右 6、上下 5，按钮间 2；两处分隔线各占 1 + 左右 3。
    let sep_after = [4usize, 7usize];
    let mut width = 12.0f32;
    for (i, b) in buttons.iter().enumerate() {
        if i > 0 {
            width += 2.0;
            if sep_after.contains(&(i - 1)) {
                width += 3.0 + 1.0 + 3.0;
            }
        }
        width += btn_width(b.label);
    }
    let height = 52.0f32;
    let gap = 11.0f32;
    let screen = ctx.content_rect();
    let sel_cx = anchor.center().x;
    let left = (sel_cx - width * 0.5).clamp(screen.left() + 8.0, (screen.right() - width - 8.0).max(screen.left() + 8.0));
    let mut top = anchor.top() - height - gap;
    let mut below = false;
    if top < screen.top() + 8.0 {
        below = true;
        top = anchor.bottom() + gap;
    }
    if top + height > screen.bottom() - 8.0 {
        top = (screen.bottom() - height - 8.0).max(screen.top() + 8.0);
    }
    let arrow_x = (sel_cx - left).clamp(22.0, (width - 22.0).max(22.0));

    let pos = pos2(left, top);
    let bar_rect = Rect::from_min_size(pos, vec2(width, height));

    // 点击工具栏外部收起。
    let pressed_outside = ctx.input(|i| {
        if i.pointer.primary_pressed() {
            i.pointer
                .interact_pos()
                .is_some_and(|p| !bar_rect.contains(p) && !state.last_pal_rect.is_some_and(|r| r.contains(p)))
        } else {
            false
        }
    });
    if pressed_outside {
        state.dismissed = true;
        state.palette = None;
        state.last_bar_rect = None;
        state.last_pal_rect = None;
        return None;
    }
    // Esc：先关调色板，再关工具栏。
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        if state.palette.is_some() {
            state.palette = None;
        } else {
            state.dismissed = true;
            state.last_bar_rect = None;
            state.last_pal_rect = None;
            return None;
        }
    }

    let alpha_color = |c: Color32| -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), ((c.a() as f32) * alpha).round() as u8)
    };
    let ink = alpha_color(style.ink);
    let muted = alpha_color(style.muted);
    let primary = alpha_color(style.primary);
    let bg = alpha_color(style.bg);
    let border = alpha_color(style.border);

    let mut clicked: Option<Action> = None;
    let mut toggle_palette: Option<Palette> = None;
    let mut color_btn_rect: Option<Rect> = None;
    let mut hl_btn_rect: Option<Rect> = None;
    let mut hovered_tip: Option<(Rect, &'static str)> = None;

    egui::Area::new(Id::unique("markd_selbar"))
        .order(Order::Foreground)
        .fixed_pos(pos + vec2(0.0, (1.0 - alpha) * 5.0))
        .interactable(true)
        .show(ctx, |ui| {
            let rect = Rect::from_min_size(ui.min_rect().min, vec2(width, height));
            ui.allocate_rect(rect, Sense::hover());
            let p = ui.painter().clone();

            // 阴影：多层圆角矩形模拟柔和投影。
            if alpha > 0.02 {
                for (i, (dy, grow, a)) in [(10.0, 2.0, 16u8), (18.0, 4.0, 10u8), (26.0, 7.0, 6u8)].iter().enumerate() {
                    let _ = i;
                    p.rect_filled(
                        rect.translate(vec2(0.0, *dy)).expand(*grow),
                        22.0 + *grow,
                        Color32::from_rgba_unmultiplied(32, 42, 96, ((*a as f32) * alpha).round() as u8),
                    );
                }
            }
            // 容器底、描边、顶部高光。
            p.rect_filled(rect, 14.0, bg);
            p.rect_stroke(rect, 14.0, Stroke::new(1.0, border), StrokeKind::Inside);
            if !style.dark {
                p.line_segment(
                    [pos2(rect.left() + 14.0, rect.top() + 1.0), pos2(rect.right() - 14.0, rect.top() + 1.0)],
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, (200.0 * alpha) as u8)),
                );
            }
            // 小三角箭头：10×10 方形旋转 45°，只画外侧两条边。
            let diag = 7.07f32;
            let (cy, tip_dir) = if below {
                (rect.top(), -1.0f32)
            } else {
                (rect.bottom(), 1.0f32)
            };
            let cx = rect.left() + arrow_x;
            let diamond = vec![
                pos2(cx - diag, cy),
                pos2(cx, cy + tip_dir * diag),
                pos2(cx + diag, cy),
                pos2(cx, cy - tip_dir * diag),
            ];
            p.add(egui::Shape::convex_polygon(diamond.clone(), bg, Stroke::NONE));
            p.line_segment([diamond[0], diamond[1]], Stroke::new(1.0, border));
            p.line_segment([diamond[1], diamond[2]], Stroke::new(1.0, border));

            let mut x = rect.left() + 6.0;
            for (i, b) in buttons.iter().enumerate() {
                if i > 0 {
                    x += 2.0;
                    if sep_after.contains(&(i - 1)) {
                        x += 3.0;
                        p.line_segment(
                            [pos2(x, rect.center().y - 11.0), pos2(x, rect.center().y + 11.0)],
                            Stroke::new(1.0, alpha_color(style.sep)),
                        );
                        x += 1.0 + 3.0;
                    }
                }
                let w = btn_width(b.label);
                let br = Rect::from_min_size(pos2(x, rect.top() + 5.0), vec2(w, 42.0));
                x += w;
                let resp = ui.interact(br, ui.scope_id().with(("selbar_btn", i)), Sense::click());
                let pal_open = b.palette.is_some() && state.palette == b.palette;
                let hovered = resp.hovered();
                if b.palette == Some(Palette::Color) {
                    color_btn_rect = Some(br);
                }
                if b.palette == Some(Palette::Highlight) {
                    hl_btn_rect = Some(br);
                }
                if let Some(pl) = b.palette {
                    if resp.clicked() {
                        toggle_palette = Some(pl);
                    }
                } else if resp.clicked() {
                    clicked = b.action;
                }
                let on = b.on || pal_open;
                let fill = if on {
                    alpha_color(style.on_bg)
                } else if hovered {
                    alpha_color(style.hover_bg)
                } else {
                    Color32::TRANSPARENT
                };
                if fill != Color32::TRANSPARENT {
                    p.rect_filled(br, 9.0, fill);
                }
                if on {
                    p.rect_stroke(br, 9.0, Stroke::new(1.0, alpha_color(style.on_border)), StrokeKind::Inside);
                }
                let fg = if on || hovered {
                    if style.dark { alpha_color(style.primary_soft) } else { primary }
                } else {
                    ink
                };
                let icon_center = pos2(br.center().x, br.top() + 5.0 + 8.5);
                let icon_rect = Rect::from_center_size(icon_center, vec2(16.0, 16.0));
                paint_icon(&p, b.icon, icon_rect, fg, 2.0);
                if let Some(sw) = b.swatch {
                    let c = Color32::from_rgba_unmultiplied(sw[0], sw[1], sw[2], (255.0 * alpha) as u8);
                    let sw_rect = Rect::from_center_size(pos2(icon_center.x, icon_center.y + 9.0), vec2(13.0, 3.0));
                    p.rect_filled(sw_rect, 2.0, c);
                }
                if b.caret {
                    let c = pos2(icon_rect.right() - 0.5, icon_rect.bottom() - 0.5);
                    let d = 2.3;
                    p.add(egui::Shape::convex_polygon(
                        vec![pos2(c.x, c.y - d), pos2(c.x + d, c.y), pos2(c.x, c.y + d), pos2(c.x - d, c.y)],
                        Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), (170.0 * alpha) as u8),
                        Stroke::NONE,
                    ));
                }
                p.text(
                    pos2(br.center().x, br.bottom() - 4.0),
                    Align2::CENTER_BOTTOM,
                    b.label,
                    FontId::proportional(10.0),
                    fg,
                );
                if hovered && state.palette.is_none() {
                    hovered_tip = Some((br, b.tip));
                }
                let _ = &mut clicked;
            }
        });

    if let Some(pl) = toggle_palette {
        state.palette = if state.palette == Some(pl) { None } else { Some(pl) };
    }
    if clicked.is_some() {
        state.palette = None;
    }

    // 悬停提示（深色小胶囊），调色板打开时隐藏以对齐网页行为。
    if let Some((br, tip)) = hovered_tip
        && state.palette.is_none()
    {
        let tip_pos = if below {
            pos2(br.center().x.clamp(screen.left() + 40.0, screen.right() - 40.0), bar_rect.top() - 10.0)
        } else {
            pos2(br.center().x.clamp(screen.left() + 40.0, screen.right() - 40.0), bar_rect.bottom() + 10.0)
        };
        egui::Area::new(Id::unique("markd_selbar_tip"))
            .order(Order::Tooltip)
            .fixed_pos(tip_pos)
            .interactable(false)
            .show(ctx, |ui| {
                let p = ui.painter().clone();
                let galley = p.layout_no_wrap(tip.to_string(), FontId::proportional(10.5), style.tooltip_ink);
                let size = galley.size() + vec2(16.0, 12.0);
                let origin = if below {
                    pos2(-size.x * 0.5, -size.y)
                } else {
                    pos2(-size.x * 0.5, 0.0)
                };
                let r = Rect::from_min_size(pos2(ui.min_rect().min.x + origin.x, ui.min_rect().min.y + origin.y), size);
                ui.allocate_rect(r, Sense::hover());
                p.rect_filled(r, 7.0, alpha_color(style.tooltip_bg));
                p.galley(
                    pos2(r.left() + 8.0, r.top() + 6.0),
                    galley,
                    alpha_color(style.tooltip_ink),
                );
            });
    }

    // 调色板浮层。
    let mut pal_action: Option<Action> = None;
    if let Some(pl) = state.palette {
        let btn_rect = match pl {
            Palette::Color => color_btn_rect,
            Palette::Highlight => hl_btn_rect,
        };
        if let Some(btn_rect) = btn_rect {
            let (colors_len, title) = match pl {
                Palette::Color => (6usize, "字体颜色"),
                Palette::Highlight => (6usize, "高亮颜色"),
            };
            let pal_w = 20.0 + colors_len as f32 * 25.0 + (colors_len as f32 - 1.0) * 7.0;
            let pal_h = 9.0 + 14.0 + 6.0 + 25.0 + 10.0;
            let px = (btn_rect.center().x - pal_w * 0.5)
                .clamp(screen.left() + 8.0, (screen.right() - pal_w - 8.0).max(screen.left() + 8.0));
            let mut py = bar_rect.bottom() + 9.0;
            if py + pal_h > screen.bottom() - 8.0 {
                py = (bar_rect.top() - 9.0 - pal_h).max(screen.top() + 8.0);
            }
            let pal_rect = Rect::from_min_size(pos2(px, py), vec2(pal_w, pal_h));
            state.last_pal_rect = Some(pal_rect);
            egui::Area::new(Id::unique("markd_selbar_palette"))
                .order(Order::Foreground)
                .fixed_pos(pal_rect.min)
                .interactable(true)
                .show(ctx, |ui| {
                    let r = Rect::from_min_size(ui.min_rect().min, pal_rect.size());
                    ui.allocate_rect(r, Sense::hover());
                    let p = ui.painter().clone();
                    for (dy, grow, a) in [(8.0, 2.0, 18u8), (16.0, 5.0, 10u8)] {
                        p.rect_filled(
                            r.translate(vec2(0.0, dy)).expand(grow),
                            16.0 + grow,
                            Color32::from_rgba_unmultiplied(20, 30, 70, ((a as f32) * alpha) as u8),
                        );
                    }
                    p.rect_filled(r, 12.0, alpha_color(style.menu_bg));
                    p.rect_stroke(r, 12.0, Stroke::new(1.0, style.menu_border), StrokeKind::Inside);
                    p.text(
                        pos2(r.left() + 10.0, r.top() + 9.0),
                        Align2::LEFT_TOP,
                        title,
                        FontId::proportional(10.0),
                        muted,
                    );
                    let row_y = r.top() + 9.0 + 14.0 + 6.0;
                    let mut sx = r.left() + 10.0;
                    for idx in 0..6usize {
                        let sr = Rect::from_min_size(pos2(sx, row_y), vec2(25.0, 25.0));
                        sx += 32.0;
                        let resp = ui.interact(sr, ui.scope_id().with(("selbar_sw", idx)), Sense::click());
                        let hover = resp.hovered();
                        let center = sr.center() + vec2(0.0, if hover { -2.0 } else { 0.0 });
                        let radius = if hover { 13.25 } else { 12.5 };
                        let is_none = pl == Palette::Highlight && idx == 5;
                        if hover {
                            p.circle_stroke(center, radius + 2.0, Stroke::new(2.0, alpha_color(style.primary_soft)));
                        }
                        if is_none {
                            p.circle_filled(center, radius, alpha_color(style.menu_bg));
                            p.circle_stroke(center, radius, Stroke::new(1.0, alpha_color(style.border)));
                            p.line_segment(
                                [
                                    pos2(center.x - radius * 0.62, center.y + radius * 0.62),
                                    pos2(center.x + radius * 0.62, center.y - radius * 0.62),
                                ],
                                Stroke::new(1.6, Color32::from_rgb(0xe1, 0x1d, 0x48)),
                            );
                        } else if let Some(rgb) = swatch_rgb(pl, idx) {
                            let c = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], (255.0 * alpha) as u8);
                            p.circle_filled(center + vec2(0.0, 1.5), radius, Color32::from_rgba_unmultiplied(20, 30, 60, (26.0 * alpha) as u8));
                            p.circle_filled(center, radius, c);
                            p.circle_stroke(center, radius, Stroke::new(1.0, Color32::from_rgba_unmultiplied(20, 30, 60, (26.0 * alpha) as u8)));
                        }
                        if resp.clicked() {
                            pal_action = Some(match pl {
                                Palette::Color => Action::TextColor(swatch_rgb(pl, idx).unwrap()),
                                Palette::Highlight if is_none => Action::ClearHighlight,
                                Palette::Highlight => Action::Highlight(swatch_rgb(pl, idx).unwrap()),
                            });
                        }
                    }
                });
        } else {
            state.palette = None;
        }
    } else {
        state.last_pal_rect = None;
    }
    if pal_action.is_some() {
        state.palette = None;
    }
    state.last_bar_rect = Some(bar_rect);
    if clicked.is_some() {
        state.last_bar_rect = Some(bar_rect);
    }
    clicked.or(pal_action)
}

fn swatch_rgb(pl: Palette, idx: usize) -> Option<[u8; 3]> {
    match pl {
        Palette::Color => TEXT_COLORS.get(idx).map(|(c, _)| *c),
        Palette::Highlight => MARK_COLORS.get(idx).map(|(c, _)| *c),
    }
}

// ------------------------------------------------------------------ 图标
// 参考网页 SVG（24×24 网格、圆头描边）按同一坐标手绘成折线/圆弧。

fn map(rect: Rect, x: f32, y: f32) -> Pos2 {
    pos2(
        rect.left() + x / 24.0 * rect.width(),
        rect.top() + y / 24.0 * rect.height(),
    )
}

fn path(p: &egui::Painter, rect: Rect, fg: Color32, pts: &[(f32, f32)], w: f32) {
    let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| map(rect, x, y)).collect();
    p.add(egui::Shape::line(pts, Stroke::new(w * rect.width() / 24.0, fg)));
}

fn arc(p: &egui::Painter, rect: Rect, fg: Color32, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, w: f32) {
    let n = 14;
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        pts.push((cx + r * a.cos(), cy + r * a.sin()));
    }
    path(p, rect, fg, &pts, w);
}

fn paint_icon(p: &egui::Painter, icon: Icon, rect: Rect, fg: Color32, sw: f32) {
    // SVG viewBox 是 24×24，线宽按同一比例缩到 16px 图标上。
    let w = sw * rect.width() / 24.0;
    match icon {
        Icon::Bold => {
            path(p, rect, fg, &[(7.0, 5.0), (13.2, 5.0)], w);
            arc(p, rect, fg, 13.2, 8.4, 3.4, -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2, w);
            path(p, rect, fg, &[(13.2, 11.8), (7.0, 11.8), (7.0, 5.0)], w);
            path(p, rect, fg, &[(7.0, 11.8), (14.0, 11.8)], w);
            arc(p, rect, fg, 14.0, 15.4, 3.6, -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2, w);
            path(p, rect, fg, &[(14.0, 19.0), (7.0, 19.0), (7.0, 11.8)], w);
        }
        Icon::Italic => {
            path(p, rect, fg, &[(10.5, 5.0), (16.0, 5.0)], w);
            path(p, rect, fg, &[(8.0, 19.0), (13.5, 19.0)], w);
            path(p, rect, fg, &[(14.5, 5.0), (9.5, 19.0)], w);
        }
        Icon::Underline => {
            path(p, rect, fg, &[(7.0, 4.5), (7.0, 11.1)], w);
            let n = 14;
            let mut pts = Vec::new();
            for i in 0..=n {
                let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / n as f32;
                pts.push((12.0 + 5.0 * a.cos(), 11.1 - 5.0 * a.sin()));
            }
            path(p, rect, fg, &pts, w);
            path(p, rect, fg, &[(17.0, 11.1), (17.0, 4.5)], w);
            path(p, rect, fg, &[(5.5, 20.0), (18.5, 20.0)], w);
        }
        Icon::Strike => {
            path(p, rect, fg, &[(5.5, 12.0), (18.5, 12.0)], w);
            path(
                p,
                rect,
                fg,
                &[(8.2, 8.2), (8.8, 6.8), (10.0, 5.6), (12.0, 5.0), (13.3, 5.0), (14.5, 5.7), (15.2, 6.9), (15.6, 8.2)],
                w,
            );
            path(
                p,
                rect,
                fg,
                &[(15.8, 15.8), (15.2, 17.2), (14.0, 18.4), (12.0, 19.0), (10.7, 19.0), (9.5, 18.3), (8.8, 17.1), (8.4, 15.8)],
                w,
            );
        }
        Icon::InlineCode => {
            path(p, rect, fg, &[(9.0, 7.2), (4.3, 12.0), (9.0, 16.8)], w);
            path(p, rect, fg, &[(15.0, 7.2), (19.7, 12.0), (15.0, 16.8)], w);
        }
        Icon::Ol => {
            for y in [6.0, 12.0, 18.0] {
                path(p, rect, fg, &[(10.0, y), (19.5, y)], w);
            }
            path(p, rect, fg, &[(4.0, 6.0), (5.0, 6.0), (5.0, 10.0)], w);
            path(p, rect, fg, &[(4.0, 10.0), (6.0, 10.0)], w);
            path(p, rect, fg, &[(6.2, 15.8), (4.0, 15.8), (6.2, 13.7), (6.2, 17.8)], w);
        }
        Icon::Ul => {
            for y in [6.0, 12.0, 18.0] {
                path(p, rect, fg, &[(9.5, y), (19.5, y)], w);
                let c = map(rect, 4.5, y);
                p.circle_filled(c, 1.25 * rect.width() / 24.0, fg);
            }
        }
        Icon::CodeBlock => {
            let r = Rect::from_min_max(map(rect, 3.0, 4.5), map(rect, 21.0, 19.5));
            p.rect_stroke(r, 3.0 * rect.width() / 24.0, Stroke::new(w * 19.0 / 24.0, fg), StrokeKind::Middle);
            path(p, rect, fg, &[(9.5, 9.0), (6.5, 12.0), (9.5, 15.0)], w * 19.0 / 20.0);
            path(p, rect, fg, &[(14.5, 9.0), (17.5, 12.0), (14.5, 15.0)], w * 19.0 / 20.0);
        }
        Icon::Color => {
            path(p, rect, fg, &[(7.2, 15.8), (12.0, 4.3), (16.8, 15.8)], w);
            path(p, rect, fg, &[(9.0, 11.8), (15.0, 11.8)], w);
        }
        Icon::Highlight => {
            path(
                p,
                rect,
                fg,
                &[(14.8, 4.2), (19.8, 9.2), (11.2, 17.8), (6.0, 17.8), (6.0, 12.8), (14.8, 4.2)],
                w * 19.0 / 20.0,
            );
            path(p, rect, fg, &[(12.8, 6.2), (17.8, 11.2)], w * 19.0 / 20.0);
            path(p, rect, fg, &[(5.0, 20.0), (19.0, 20.0)], w * 19.0 / 20.0);
        }
    }
}

/// 方便测试/外部复用的按钮总数。
pub const BUTTON_COUNT: usize = 10;
