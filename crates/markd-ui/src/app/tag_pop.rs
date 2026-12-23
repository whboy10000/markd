//! 行内标签 `[[内容]]` 的背景色弹窗：1:1 对齐参考页 `.tag-pop`（312px 圆角 18 卡片、
//! 箭头、徽标 `[[]]`、6 列色块网格、选中 ✓ 徽标、悬停浮起、关闭按钮旋转、底部当前色）。
//!
//! 交互：
//! - 工具栏「标签」插入后自动弹出（锚在按钮下方），点色块即时改色并记住上次选择；
//! - 渲染态点击标签 → 先进入编辑显露 `[[…]]` 部分源码，同时打开本弹窗（锚在标签下方）；
//! - Esc / 点 × / 点外部关闭；自定义色块打开独立的取色面板，实时应用到标签。

use super::paint::{ToolbarPalette, lerp_color, paint_gradient_rounded};
use super::*;
use crate::render::{TAG_PRESETS, TagChoice, rgb_to_hex};
use egui::{Color32, Pos2, Rect, Vec2};

const W: f32 = 312.0;
const H: f32 = 180.0;
const RADIUS: f32 = 18.0;
const SWATCH_W: f32 = 36.0;
const SWATCH_H: f32 = 32.0;
const SWATCH_RADIUS: f32 = 10.0;
const COLS: usize = 6;
const SWATCH_COUNT: usize = 11; // 无背景 + 9 预设 + 自定义

const EASE_OUT: (f32, f32, f32, f32) = (0.22, 1.0, 0.36, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TagTarget {
    pub block: usize,
    pub ordinal: usize,
}

pub(super) struct TagPopState {
    pub open: bool,
    anchor: Rect,
    target: Option<TagTarget>,
    is_new: bool,
    wrapped: bool,
    choice: TagChoice,
    custom_rgb: [u8; 3],
    custom_picker: bool,
    opened_at: f64,
    closing_at: Option<f64>,
    return_focus: bool,
    /// 每个色块的悬停 / 按下动画进度（0..1）。
    anim: [f32; SWATCH_COUNT],
    hovered_idx: Option<usize>,
    close_hover: f32,
    /// 主弹窗与取色面板的屏幕矩形（外部点击判定 / 定位）。
    popup_rect: Rect,
    picker_rect: Rect,
    /// 上帧是否正在拖动取色器里的滑块（避免颜色变化触发的重绘被外部点击误判）。
    last_frame: f64,
}

impl Default for TagPopState {
    fn default() -> Self {
        Self {
            open: false,
            anchor: Rect::NOTHING,
            target: None,
            is_new: false,
            wrapped: false,
            choice: TagChoice::default(),
            custom_rgb: [139, 92, 246],
            custom_picker: false,
            opened_at: 0.0,
            closing_at: None,
            return_focus: false,
            anim: [0.0; SWATCH_COUNT],
            hovered_idx: None,
            close_hover: 0.0,
            popup_rect: Rect::NOTHING,
            picker_rect: Rect::NOTHING,
            last_frame: 0.0,
        }
    }
}

impl TagPopState {
    pub(super) fn is_open(&self) -> bool {
        self.open && self.closing_at.is_none()
    }

    fn open_at(
        &mut self,
        anchor: Rect,
        target: Option<TagTarget>,
        is_new: bool,
        wrapped: bool,
        choice: TagChoice,
        now: f64,
    ) {
        let same_target = self.open
            && self.closing_at.is_none()
            && self.target == target
            && self.is_new == is_new;
        self.open = true;
        self.closing_at = None;
        self.anchor = anchor;
        self.target = target;
        self.is_new = is_new;
        self.wrapped = wrapped;
        if let TagChoice::Custom(rgb) = &choice {
            self.custom_rgb = *rgb;
        }
        // 同一个标签连续点工具条 / 再次点击：不重播展开动画，只挪位置。
        if !same_target {
            self.choice = choice;
            self.opened_at = now;
            self.custom_picker = false;
            self.anim = [0.0; SWATCH_COUNT];
        }
        self.return_focus = false;
    }

    fn start_close(&mut self, now: f64, return_focus: bool) {
        if !self.open || self.closing_at.is_some() {
            return;
        }
        self.closing_at = Some(now);
        self.return_focus = return_focus;
        self.custom_picker = false;
    }

    pub(super) fn force_close(&mut self) {
        self.open = false;
        self.closing_at = None;
        self.custom_picker = false;
        self.target = None;
    }
}

struct TpPal {
    dark: bool,
    card: Color32,
    border: Color32,
    line: Color32,
    pill: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    primary2: Color32,
    glow: Color32,
    foot_bg: Color32,
    shadow_big: Color32,
    shadow_mid: Color32,
    shadow_small: Color32,
}

impl TpPal {
    fn new(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let tp = ToolbarPalette::from_dark(dark);
        let rgba = Color32::from_rgba_unmultiplied;
        Self {
            dark,
            card: tp.card,
            border: if dark {
                rgba(255, 255, 255, 33)
            } else {
                rgba(20, 30, 60, 31)
            },
            line: if dark {
                rgba(255, 255, 255, 18)
            } else {
                rgba(20, 30, 60, 18)
            },
            pill: tp.pill,
            ink: tp.ink,
            ink_soft: tp.ink_soft,
            muted: tp.muted,
            primary: tp.primary,
            primary2: tp.primary2,
            glow: tp.glow,
            foot_bg: if dark {
                rgba(255, 255, 255, 5)
            } else {
                Color32::from_rgb(0xf8, 0xf9, 0xfd)
            },
            shadow_big: if dark {
                rgba(0, 0, 0, 160)
            } else {
                rgba(28, 40, 100, 92)
            },
            shadow_mid: if dark {
                rgba(0, 0, 0, 105)
            } else {
                rgba(28, 40, 100, 40)
            },
            shadow_small: if dark {
                rgba(0, 0, 0, 80)
            } else {
                rgba(20, 30, 60, 15)
            },
        }
    }
}

fn shadow_blob(painter: &egui::Painter, rect: Rect, radius: u8, blur: f32, color: Color32) {
    let base = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), color.a());
    let mut r = rect;
    for i in 0..6 {
        let t = i as f32 / 5.0;
        let a = (base.a() as f32 * 0.14 * (1.0 - t * 0.6)).max(1.0) as u8;
        let c = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), a);
        let grow = blur * t * 0.5;
        painter.rect_filled(
            r.expand(grow),
            egui::CornerRadius::same(radius.saturating_add((grow * 0.5) as u8)),
            c,
        );
        r = r.shrink(0.0);
    }
}

fn text_at(
    painter: &egui::Painter,
    pos: Pos2,
    align: egui::Align2,
    text: &str,
    size: f32,
    color: Color32,
    bold: bool,
) {
    let font = if bold {
        egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
    } else {
        egui::FontId::proportional(size)
    };
    painter.text(pos, align, text, font, color);
}

fn mono_font(size: f32, bold: bool) -> egui::FontId {
    if bold {
        egui::FontId::new(size, egui::FontFamily::Name("markd-code-bold".into()))
    } else {
        egui::FontId::new(size, egui::FontFamily::Monospace)
    }
}

/// 圆角矩形的轮廓采样点（顺时针，从左上圆角之前开始），用于自绘 conic-gradient 彩虹环。
fn rounded_rect_outline(rect: Rect, radius: f32, steps: usize) -> Vec<Pos2> {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut pts = Vec::new();
    let corners = [
        (
            Pos2::new(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
        ),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (
            Pos2::new(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
        ),
        (
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
        ),
    ];
    let edge = [
        (
            Pos2::new(rect.left() + r, rect.top()),
            Pos2::new(rect.right() - r, rect.top()),
        ),
        (
            Pos2::new(rect.right(), rect.top() + r),
            Pos2::new(rect.right(), rect.bottom() - r),
        ),
        (
            Pos2::new(rect.right() - r, rect.bottom()),
            Pos2::new(rect.left() + r, rect.bottom()),
        ),
        (
            Pos2::new(rect.left(), rect.bottom() - r),
            Pos2::new(rect.left(), rect.top() + r),
        ),
    ];
    for i in 0..4 {
        let (a, b) = edge[i];
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            pts.push(a.lerp(b, t));
        }
        let (c, start) = corners[i];
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let ang = start + t * std::f32::consts::FRAC_PI_2;
            pts.push(c + Vec2::new(ang.cos(), ang.sin()) * r);
        }
    }
    pts
}

fn conic_color(t: f32) -> Color32 {
    let stops: [(f32, [f32; 3]); 6] = [
        (0.0, [244.0, 63.0, 94.0]),  // rose #f43f5e
        (0.2, [245.0, 158.0, 11.0]), // amber #f59e0b
        (0.4, [34.0, 197.0, 94.0]),  // green #22c55e
        (0.6, [14.0, 165.0, 233.0]), // sky #0ea5e9
        (0.8, [139.0, 92.0, 246.0]), // violet #8b5cf6
        (1.0, [244.0, 63.0, 94.0]),
    ];
    let t = t.rem_euclid(1.0);
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t >= t0 && t <= t1 {
            let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return Color32::from_rgb(
                (c0[0] + (c1[0] - c0[0]) * k) as u8,
                (c0[1] + (c1[1] - c0[1]) * k) as u8,
                (c0[2] + (c1[2] - c0[2]) * k) as u8,
            );
        }
    }
    Color32::from_rgb(244, 63, 94)
}

fn paint_custom_swatch(painter: &egui::Painter, rect: Rect, pal: &TpPal) {
    // 外圈：圆角矩形轮廓的 conic-gradient 彩虹环（rose→amber→green→sky→violet）。
    let outer = rounded_rect_outline(rect, 10.0, 10);
    let inner = rounded_rect_outline(rect.shrink(4.0), 6.0, 10);
    let n = outer.len();
    // 从 210deg（约左上偏下）开始绕一圈，近似参考页 `conic-gradient(from 210deg,…)`。
    let start_shift = 0.12f32;
    let mut mesh = egui::Mesh::default();
    for i in 0..n {
        let j = (i + 1) % n;
        let t0 = (i as f32 / n as f32 + start_shift).rem_euclid(1.0);
        let t1 = (j as f32 / n as f32 + start_shift).rem_euclid(1.0);
        let c0 = if j == 0 {
            conic_color(0.9999)
        } else {
            conic_color(t0)
        };
        let c1 = if j == 0 {
            conic_color(1.0)
        } else {
            conic_color(t1)
        };
        let base = mesh.vertices.len() as u32;
        // egui 的 Mesh 颜色是顶点色，不支持直接透明，环外面用不了透明；
        // 直接画实心环（外圈到内圈），内圈随后用卡片色盖掉。
        let uv = egui::epaint::WHITE_UV;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: outer[i],
            uv,
            color: c0,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: outer[j],
            uv,
            color: c1,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: inner[j],
            uv,
            color: c1,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: inner[i],
            uv,
            color: c0,
        });
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    painter.add(egui::Shape::mesh(mesh));
    // 内嵌卡片（inset 4, radius 6）+ 中间「+」
    painter.rect_filled(rect.shrink(4.0), egui::CornerRadius::same(6), pal.card);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "+",
        egui::FontId::proportional(17.0),
        pal.ink,
    );
}

fn paint_dashed_rounded_border(painter: &egui::Painter, rect: Rect, color: Color32) {
    let r = 10.0f32.min(rect.width() * 0.5).min(rect.height() * 0.5);
    // 简化为四条虚线边（圆角处不画，视觉上足够接近参考页的虚线边框）。
    let x0 = rect.left() + r * 0.4;
    let x1 = rect.right() - r * 0.4;
    let y0 = rect.top();
    let y1 = rect.bottom();
    let dash = 3.0;
    let gap = 2.5;
    let stroke = egui::Stroke::new(1.0, color);
    let mut x = x0;
    while x < x1 {
        painter.line_segment(
            [Pos2::new(x, y0), Pos2::new((x + dash).min(x1), y0)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(x, y1), Pos2::new((x + dash).min(x1), y1)],
            stroke,
        );
        x += dash + gap;
    }
    let mut y = rect.top() + r * 0.4;
    let ye = rect.bottom() - r * 0.4;
    while y < ye {
        painter.line_segment(
            [
                Pos2::new(rect.left(), y),
                Pos2::new(rect.left(), (y + dash).min(ye)),
            ],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(rect.right(), y),
                Pos2::new(rect.right(), (y + dash).min(ye)),
            ],
            stroke,
        );
        y += dash + gap;
    }
}

pub(super) struct TagPopOut {
    pub focus_editor: bool,
    pub status: Option<String>,
}

/// 每帧画标签背景色弹窗并处理改色 / 自定义取色 / 关闭。
pub(super) fn show(
    ctx: &egui::Context,
    theme: &Theme,
    st: &mut TagPopState,
    doc: &mut Document,
    editor_state: &mut EditorState,
    config: &mut Config,
) -> TagPopOut {
    let mut out = TagPopOut {
        focus_editor: false,
        status: None,
    };
    if !st.open {
        return out;
    }
    let now = ctx.input(|i| i.time);
    let dt = (now - st.last_frame).clamp(0.0, 0.05) as f32;
    st.last_frame = now;
    if let Some(t0) = st.closing_at
        && now - t0 >= 0.18
    {
        st.force_close();
        return out;
    }

    // 目标标签被删 / 块被改没了：自动关闭。
    let target_info = st
        .target
        .and_then(|t| editor::wiki_tag_info(doc, t.block, t.ordinal));
    if st.target.is_some() && target_info.is_none() {
        st.start_close(now, false);
    }
    let target_info = target_info;

    let pal = TpPal::new(theme);
    let screen = ctx
        .input(|i| i.raw.screen_rect)
        .unwrap_or_else(|| ctx.content_rect());
    let anchor = if st.anchor.is_positive() {
        st.anchor
    } else {
        Rect::from_min_size(screen.center(), Vec2::new(1.0, 1.0))
    };
    let left = (anchor.center().x - W * 0.5).clamp(
        screen.left() + 10.0,
        (screen.right() - W - 10.0).max(screen.left() + 10.0),
    );
    let mut top = anchor.bottom() + 11.0;
    let mut above = false;
    if top + H > screen.bottom() - 10.0 && anchor.top() - 11.0 - H > 6.0 {
        top = anchor.top() - 11.0 - H;
        above = true;
    }
    if top + H > screen.bottom() - 8.0 {
        top = (screen.bottom() - H - 8.0).max(8.0);
    }
    if top < 8.0 {
        top = 8.0;
    }
    let popup = Rect::from_min_size(Pos2::new(left, top), Vec2::new(W, H));
    let ax = (anchor.center().x - left).clamp(20.0, W - 20.0);
    st.popup_rect = popup;
    if !st.custom_picker {
        st.picker_rect = Rect::NOTHING;
    }

    // Esc 关闭并归还编辑区焦点。
    if st.closing_at.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.start_close(now, true);
    }
    // 点弹窗 / 取色面板 / 锚点（标签或工具条按钮）之外：关闭，不抢焦点。
    let press = ctx
        .input(|i| i.pointer.any_pressed())
        .then(|| ctx.input(|i| i.pointer.press_origin()))
        .flatten();
    if st.closing_at.is_none()
        && let Some(p) = press
    {
        let on_anchor = anchor.expand(8.0).contains(p);
        let in_popup = popup.contains(p);
        let in_picker = st.custom_picker && st.picker_rect.contains(p);
        if !in_popup && !in_picker && !on_anchor {
            st.start_close(now, false);
        }
    }
    let closing = st.closing_at.is_some();

    // 开关动画：opacity .16s ease；transform .24s cubic-bezier(.22,1,.36,1)。
    let (opacity, scaling, dy) = if let Some(t0) = st.closing_at {
        let p = ((now - t0) / 0.16).clamp(0.0, 1.0);
        (1.0 - p, 1.0 - 0.05 * p, -8.0 * p)
    } else {
        let open_p = ((now - st.opened_at) / 0.24).clamp(0.0, 1.0);
        let e = crate::editor::cubic_bezier_ease(open_p as f32, EASE_OUT) as f64;
        let alpha = ((now - st.opened_at) / 0.16).clamp(0.0, 1.0);
        (alpha, 0.95 + 0.05 * e, -8.0 * (1.0 - e))
    };
    let opacity = opacity as f32;
    let scaling = scaling as f32;
    let dy = dy as f32;
    if closing || opacity < 1.0 || scaling < 1.0 - 1e-4 {
        ctx.request_repaint_after(std::time::Duration::from_millis(8));
    }

    let layer_id = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("markd_tag_pop"));
    let ox = popup.center().x;
    let oy = if above { popup.bottom() } else { popup.top() };
    let transform = egui::emath::TSTransform {
        scaling,
        translation: Vec2::new(ox * (1.0 - scaling), oy * (1.0 - scaling) + dy),
    };
    if (scaling - 1.0).abs() > 1e-4 || dy.abs() > 1e-4 {
        ctx.set_transform_layer(layer_id, transform);
    } else {
        ctx.set_transform_layer(layer_id, egui::emath::TSTransform::IDENTITY);
    }

    let mut clicked: Option<usize> = None;
    let mut close_clicked = false;
    let mut custom_changed: Option<[u8; 3]> = None;

    // 当前弹窗显示用的配色（目标标签被删时用最后选择的配色）
    let active_choice = st.choice.clone();
    let active_idx: usize = match &active_choice {
        TagChoice::None => 0,
        TagChoice::Preset(i) => 1 + (*i).min(8),
        TagChoice::Custom(_) => 10,
    };

    // 每帧缓慢把动画进度推向目标（悬停 / 关闭按钮）。
    let primary_down = ctx.input(|i| i.pointer.primary_down());
    egui::Area::new(egui::Id::unique("markd_tag_pop"))
        .order(egui::Order::Foreground)
        .fixed_pos(popup.min)
        .interactable(!closing)
        .show(ctx, |ui| {
            ui.set_opacity(opacity);
            let (full, _resp) = ui.allocate_exact_size(Vec2::new(W, H), egui::Sense::hover());
            let mut painter = ui.painter().clone();
            painter.set_opacity(opacity);

            // ---------- 阴影 + 箭头 + 弹体 ----------
            shadow_blob(
                &painter,
                full.shrink(8.0).translate(Vec2::new(0.0, 22.0)),
                18,
                42.0,
                pal.shadow_big,
            );
            shadow_blob(
                &painter,
                full.shrink(2.0).translate(Vec2::new(0.0, 9.0)),
                18,
                18.0,
                pal.shadow_mid,
            );
            shadow_blob(
                &painter,
                full.translate(Vec2::new(0.0, 2.0)),
                18,
                6.0,
                pal.shadow_small,
            );
            let ah = 8.5f32;
            let arrow_center = Pos2::new(left + ax, if above { full.bottom() } else { full.top() });
            let diamond = vec![
                arrow_center + Vec2::new(0.0, -ah),
                arrow_center + Vec2::new(ah, 0.0),
                arrow_center + Vec2::new(0.0, ah),
                arrow_center + Vec2::new(-ah, 0.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                diamond.clone(),
                pal.card,
                egui::Stroke::NONE,
            ));
            let border_stroke = egui::Stroke::new(1.0, pal.border);
            if above {
                painter.line_segment([diamond[2], diamond[3]], border_stroke);
                painter.line_segment([diamond[3], diamond[0]], border_stroke);
            } else {
                painter.line_segment([diamond[3], diamond[0]], border_stroke);
                painter.line_segment([diamond[0], diamond[1]], border_stroke);
            }
            painter.rect(
                full,
                egui::CornerRadius::same(RADIUS as u8),
                pal.card,
                border_stroke,
                egui::StrokeKind::Inside,
            );
            // inset 0 1px 0 白色高光
            let hi = if pal.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 15)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 178)
            };
            painter.line_segment(
                [
                    Pos2::new(full.left() + 18.0, full.top() + 1.0),
                    Pos2::new(full.right() - 18.0, full.top() + 1.0),
                ],
                egui::Stroke::new(1.0, hi),
            );
            // 抹掉箭头压住的边线，让箭头与弹体连成一体
            let mask = if above {
                vec![
                    arrow_center + Vec2::new(-(ah - 1.0), 0.0),
                    arrow_center + Vec2::new(0.0, -(ah - 1.0)),
                    arrow_center + Vec2::new(ah - 1.0, 0.0),
                ]
            } else {
                vec![
                    arrow_center + Vec2::new(-(ah - 1.0), 0.0),
                    arrow_center + Vec2::new(0.0, ah - 1.0),
                    arrow_center + Vec2::new(ah - 1.0, 0.0),
                ]
            };
            painter.add(egui::Shape::convex_polygon(
                mask,
                pal.card,
                egui::Stroke::NONE,
            ));

            // ---------- 头部 ----------
            let ix = full.left();
            let iy = full.top();
            let badge = Rect::from_min_size(Pos2::new(ix + 13.0, iy + 13.0), Vec2::splat(36.0));
            shadow_blob(
                &painter,
                badge.translate(Vec2::new(0.0, 8.0)),
                12,
                16.0,
                pal.glow,
            );
            paint_gradient_rounded(&painter, badge, 12, pal.primary, pal.primary2);
            painter.line_segment(
                [
                    Pos2::new(badge.left() + 8.0, badge.top() + 1.0),
                    Pos2::new(badge.right() - 8.0, badge.top() + 1.0),
                ],
                egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 72)),
            );
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "[[]]",
                mono_font(10.0, true),
                Color32::WHITE,
            );

            let ttl_x = badge.right() + 10.0;
            text_at(
                &painter,
                Pos2::new(ttl_x, iy + 13.0 + 1.0),
                egui::Align2::LEFT_TOP,
                "标签背景色",
                14.0,
                pal.ink,
                true,
            );
            let sub = if st.is_new {
                if st.wrapped {
                    "已包裹选中文字 · 点击色块设置背景".to_string()
                } else {
                    "已插入 [[]] · 点击色块设置背景".to_string()
                }
            } else {
                let content = target_info
                    .as_ref()
                    .map(|(c, _)| c.trim().to_string())
                    .unwrap_or_default();
                if content.is_empty() {
                    "选择标签的背景色".to_string()
                } else {
                    let shown: String = if content.chars().count() > 12 {
                        format!("{}…", content.chars().take(12).collect::<String>())
                    } else {
                        content
                    };
                    format!("更换 {} 的背景色", shown)
                }
            };
            // 副标题单行省略：超出宽度截断加省略号
            let sub_max_w = (full.right() - 13.0 - 30.0 - ttl_x - 4.0).max(80.0);
            let sub_shown = fit_text(&painter, &sub, 11.0, sub_max_w);
            text_at(
                &painter,
                Pos2::new(ttl_x, iy + 13.0 + 18.0 + 3.0),
                egui::Align2::LEFT_TOP,
                &sub_shown,
                11.0,
                pal.muted,
                false,
            );

            // 关闭按钮 30×30（hover 底 pill、主题色、旋转 90° 带回弹）
            let close_rect = Rect::from_min_size(
                Pos2::new(full.right() - 13.0 - 30.0, iy + 13.0 + 3.0),
                Vec2::splat(30.0),
            );
            let close_resp = ui.interact(
                close_rect,
                egui::Id::unique("markd_tag_pop_close"),
                egui::Sense::click(),
            );
            let target_close = if close_resp.hovered() { 1.0 } else { 0.0 };
            st.close_hover += (target_close - st.close_hover) * (dt * 14.0).min(1.0);
            if st.close_hover > 0.01 {
                painter.rect_filled(
                    close_rect,
                    egui::CornerRadius::same(9),
                    lerp_color(pal.card, pal.pill, st.close_hover),
                );
            }
            let ccol = lerp_color(pal.muted, pal.primary, st.close_hover);
            let ease_back = |t: f32| -> f32 {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            };
            let ang = std::f32::consts::FRAC_PI_2 * ease_back(st.close_hover.clamp(0.0, 1.2));
            let cc = close_rect.center();
            let d = 3.0f32;
            let rot = |dx: f32, dy: f32| -> Pos2 {
                cc + Vec2::new(
                    dx * ang.cos() - dy * ang.sin(),
                    dx * ang.sin() + dy * ang.cos(),
                )
            };
            let cstroke = egui::Stroke::new(1.6, ccol);
            painter.line_segment([rot(-d, -d), rot(d, d)], cstroke);
            painter.line_segment([rot(d, -d), rot(-d, d)], cstroke);
            if close_resp.clicked() {
                close_clicked = true;
            }

            // ---------- 6 列色块网格 ----------
            let gx = full.left() + 13.0;
            let gy = full.top() + 61.0;
            let gap_x = 6.0;
            let col_w = (W - 26.0 - gap_x * (COLS as f32 - 1.0)) / COLS as f32;
            let row_h = SWATCH_H + 7.0;
            let mut hovered_idx = None;
            for i in 0..SWATCH_COUNT {
                let col = i % COLS;
                let row = i / COLS;
                let cx = gx + col_w * (col as f32 + 0.5);
                let cy = gy + row as f32 * row_h + SWATCH_H * 0.5;
                let rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(SWATCH_W, SWATCH_H));
                let resp = ui.interact(
                    rect.expand(2.0),
                    egui::Id::unique(("markd_tag_sw", i)),
                    egui::Sense::click(),
                );
                let hovered = resp.hovered();
                if hovered {
                    hovered_idx = Some(i);
                }
                let pressed = hovered && primary_down;
                let target_scale = if pressed {
                    0.95
                } else if hovered {
                    1.06
                } else {
                    1.0
                };
                let speed = if hovered { 16.0 } else { 10.0 };
                st.anim[i] += (target_scale - st.anim[i]) * (dt * speed).min(1.0);
                let scale = if st.anim[i] <= 0.0 { 1.0 } else { st.anim[i] };
                let lift = if hovered {
                    -2.0 * ((scale - 1.0) / 0.06).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let draw_rect = Rect::from_center_size(
                    rect.center() + Vec2::new(0.0, lift),
                    rect.size() * scale,
                );
                let selected = i == active_idx;
                draw_swatch(&painter, &pal, i, draw_rect, selected, hovered, &st.choice);
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
            st.hovered_idx = hovered_idx;
            // 悬停时浮起阴影 + 选中 ✓ 徽标（与参考页一致：徽标画在缩放后色块右上角）
            if let Some(i) = hovered_idx {
                let col = i % COLS;
                let row = i / COLS;
                let cx = gx + col_w * (col as f32 + 0.5);
                let cy = gy + row as f32 * row_h + SWATCH_H * 0.5;
                let rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(SWATCH_W, SWATCH_H));
                let scale = st.anim[i].max(1.0);
                let draw_rect = Rect::from_center_size(
                    rect.center() + Vec2::new(0.0, -2.0),
                    rect.size() * scale,
                );
                if i == active_idx {
                    paint_check_badge(&painter, draw_rect, &pal, i);
                }
            } else if active_idx < SWATCH_COUNT {
                let i = active_idx;
                let col = i % COLS;
                let row = i / COLS;
                let cx = gx + col_w * (col as f32 + 0.5);
                let cy = gy + row as f32 * row_h + SWATCH_H * 0.5;
                let rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(SWATCH_W, SWATCH_H));
                paint_check_badge(&painter, rect, &pal, i);
            }

            // ---------- 底部 footer ----------
            let foot = Rect::from_min_max(
                Pos2::new(full.left() + 1.0, full.bottom() - 36.0),
                Pos2::new(full.right() - 1.0, full.bottom() - 1.0),
            );
            painter.rect_filled(
                foot,
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: RADIUS as u8 - 1,
                    se: RADIUS as u8 - 1,
                },
                pal.foot_bg,
            );
            painter.line_segment(
                [
                    Pos2::new(full.left() + 1.0, foot.top()),
                    Pos2::new(full.right() - 1.0, foot.top()),
                ],
                egui::Stroke::new(1.0, pal.line),
            );
            let cur_name = match &st.choice {
                TagChoice::Custom(_) => st.choice.name(),
                _ => st.choice.name(),
            };
            let fy = foot.center().y + 0.5;
            let cur_x = full.left() + 13.0;
            let w_cur = painter
                .layout_no_wrap("当前".into(), egui::FontId::proportional(11.0), pal.muted)
                .size()
                .x;
            text_at(
                &painter,
                Pos2::new(cur_x, fy),
                egui::Align2::LEFT_CENTER,
                "当前",
                11.0,
                pal.muted,
                false,
            );
            let name_x = cur_x + w_cur + 4.0;
            let max_name_w = (full.right() - 140.0 - name_x).max(40.0);
            let name_shown = fit_text(&painter, &cur_name, 11.0, max_name_w);
            text_at(
                &painter,
                Pos2::new(name_x, fy),
                egui::Align2::LEFT_CENTER,
                &name_shown,
                11.0,
                pal.ink,
                true,
            );
            // 右侧提示：`Esc` 键帽 + 关闭 · 点击即生效
            let kbd_text = "Esc";
            let kbd_font = mono_font(9.0, true);
            let kbd_gal = painter.layout_no_wrap(kbd_text.into(), kbd_font, pal.ink_soft);
            let kbd_rect = Rect::from_min_size(
                Pos2::new(full.right() - 13.0 - 118.0, fy - 8.5),
                Vec2::new(kbd_gal.size().x + 10.0, 17.0),
            );
            painter.rect(
                kbd_rect,
                egui::CornerRadius::same(5),
                pal.card,
                egui::Stroke::new(1.0, pal.border),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                Pos2::new(
                    kbd_rect.center().x - kbd_gal.size().x * 0.5,
                    kbd_rect.center().y - kbd_gal.size().y * 0.5,
                ),
                kbd_gal,
                pal.ink_soft,
            );
            let tail_x = kbd_rect.right() + 4.0;
            let tail = "关闭 · 点击即生效";
            let tail_gal =
                painter.layout_no_wrap(tail.into(), egui::FontId::proportional(10.0), pal.muted);
            let tail_x = (full.right() - 13.0 - tail_gal.size().x).max(tail_x);
            painter.galley(
                Pos2::new(tail_x, fy - tail_gal.size().y * 0.5),
                tail_gal,
                pal.muted,
            );
        });

    // ---------- 自定义取色面板 ----------
    if st.custom_picker && !closing {
        let pick_w = 244.0;
        let pick_x =
            (popup.right() - pick_w).clamp(screen.left() + 10.0, screen.right() - pick_w - 10.0);
        let mut pick_y = popup.bottom() + 8.0;
        if pick_y + 270.0 > screen.bottom() - 8.0 {
            pick_y = (popup.top() - 8.0 - 260.0).max(screen.top() + 8.0);
        }
        let mut c32 = Color32::from_rgb(st.custom_rgb[0], st.custom_rgb[1], st.custom_rgb[2]);
        egui::Area::new(egui::Id::unique("markd_tag_custom_picker"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(pick_x, pick_y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(egui::CornerRadius::same(14))
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(pick_w - 20.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "自定义颜色 {}",
                                rgb_to_hex(st.custom_rgb)
                            ))
                            .size(11.5)
                            .color(pal.ink),
                        );
                        ui.add_space(4.0);
                        if egui::color_picker::color_picker_color32(
                            ui,
                            &mut c32,
                            egui::widgets::color_picker::Alpha::Opaque,
                        ) {
                            custom_changed = Some([c32.r(), c32.g(), c32.b()]);
                        }
                    });
            });
        st.picker_rect = ctx
            .memory(|m| m.area_rect(egui::Id::unique("markd_tag_custom_picker")))
            .unwrap_or(Rect::NOTHING);
    }

    // ---------- 处理点击 ----------
    if close_clicked {
        st.start_close(now, true);
    }
    if let Some(i) = clicked {
        match i {
            0 => apply_choice(st, doc, editor_state, config, TagChoice::None),
            1..=9 => apply_choice(st, doc, editor_state, config, TagChoice::Preset(i - 1)),
            _ => {
                if matches!(st.choice, TagChoice::Custom(_)) {
                    st.custom_picker = !st.custom_picker;
                } else {
                    let rgb = st.custom_rgb;
                    apply_choice(st, doc, editor_state, config, TagChoice::Custom(rgb));
                    st.custom_picker = true;
                }
            }
        }
        out.status = Some(format!("标签背景 → {}", st.choice.name()));
        out.focus_editor = true;
        ctx.request_repaint();
    }
    if let Some(rgb) = custom_changed {
        st.custom_rgb = rgb;
        apply_choice(st, doc, editor_state, config, TagChoice::Custom(rgb));
        out.status = Some(format!("标签背景 → 自定义 {}", rgb_to_hex(rgb)));
        ctx.request_repaint();
    }
    // 选色时点色块不抢编辑区焦点：把焦点交还编辑器（取色面板里的输入框除外）。
    if out.focus_editor && !st.custom_picker {
        editor_state.focus_req = Some(editor_state.active);
    }
    if st.return_focus && st.closing_at.is_some() {
        st.return_focus = false;
        editor_state.focus_req = Some(editor_state.active);
    }
    if closing && out.status.is_none() {
        st.return_focus = false;
    }
    out
}

fn apply_choice(
    st: &mut TagPopState,
    doc: &mut Document,
    editor_state: &mut EditorState,
    config: &mut Config,
    choice: TagChoice,
) {
    st.choice = choice.clone();
    config.tag_color = choice.to_config_string();
    config.save();
    if let Some(t) = st.target {
        editor::set_wiki_tag_color(doc, editor_state, t.block, t.ordinal, &choice.suffix());
    }
}

fn fit_text(painter: &egui::Painter, text: &str, size: f32, max_w: f32) -> String {
    let font = egui::FontId::proportional(size);
    let full = painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x;
    if full <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        let w = painter
            .layout_no_wrap(s, font.clone(), Color32::WHITE)
            .size()
            .x;
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

fn draw_swatch(
    painter: &egui::Painter,
    pal: &TpPal,
    idx: usize,
    rect: Rect,
    selected: bool,
    hovered: bool,
    choice: &TagChoice,
) {
    let radius = egui::CornerRadius::same(SWATCH_RADIUS as u8);
    // 选中态外圈：0 0 0 4px primary + 0 0 0 2px card（先画在色块下层）
    if selected {
        painter.rect_stroke(
            rect.expand(4.0),
            egui::CornerRadius::same(SWATCH_RADIUS as u8 + 4),
            egui::Stroke::new(2.0, pal.primary),
            egui::StrokeKind::Middle,
        );
        painter.rect_stroke(
            rect.expand(1.5),
            egui::CornerRadius::same(SWATCH_RADIUS as u8 + 2),
            egui::Stroke::new(2.0, pal.card),
            egui::StrokeKind::Middle,
        );
    }
    if idx == 0 {
        // 无背景：虚线边框 + 斜杠 + 居中「无」
        if hovered {
            painter.rect_filled(rect, radius, pal.pill);
        }
        paint_dashed_rounded_border(painter, rect, pal.border);
        let cc = rect.center();
        let dx = (SWATCH_W * 0.5 - 7.0) * 0.55;
        let dy = dx * 0.5317;
        painter.line_segment(
            [
                Pos2::new(cc.x - dx, cc.y + dy),
                Pos2::new(cc.x + dx, cc.y - dy),
            ],
            egui::Stroke::new(1.0, pal.border),
        );
        let font = egui::FontId::proportional(10.0);
        let gal = painter.layout_no_wrap("无".into(), font, pal.muted);
        let bg = Rect::from_center_size(cc, gal.size() + Vec2::new(4.0, 0.0));
        painter.rect_filled(bg, egui::CornerRadius::same(3), pal.card);
        painter.galley(
            Pos2::new(cc.x - gal.size().x * 0.5, cc.y - gal.size().y * 0.5),
            gal,
            pal.muted,
        );
        return;
    }
    if idx == 10 {
        // 自定义：conic 彩虹环 + 内嵌卡片 + 「+」
        if hovered {
            shadow_blob(
                painter,
                rect.translate(Vec2::new(0.0, 6.0)),
                10,
                12.0,
                Color32::from_rgba_unmultiplied(139, 92, 246, 140),
            );
        }
        paint_custom_swatch(painter, rect, pal);
        return;
    }
    let p = &TAG_PRESETS[idx - 1];
    let bg = if pal.dark {
        Color32::from_rgba_unmultiplied(p.bg_dark[0], p.bg_dark[1], p.bg_dark[2], 255)
    } else {
        Color32::from_rgb(p.bg[0], p.bg[1], p.bg[2])
    };
    let ink_rgb = if pal.dark { p.ink_dark } else { p.ink };
    let ink = Color32::from_rgb(ink_rgb[0], ink_rgb[1], ink_rgb[2]);
    if hovered {
        let sw = p.swatch;
        shadow_blob(
            painter,
            rect.translate(Vec2::new(0.0, 6.0)),
            10,
            12.0,
            Color32::from_rgba_unmultiplied(sw[0], sw[1], sw[2], 150),
        );
    }
    painter.rect_filled(rect, radius, bg);
    let border_c = if pal.dark {
        Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), 36)
    } else {
        Color32::from_rgba_unmultiplied(p.ink[0], p.ink[1], p.ink[2], 36)
    };
    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, border_c),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "#",
        mono_font(11.0, true),
        ink,
    );
    let _ = choice;
}

fn paint_check_badge(painter: &egui::Painter, rect: Rect, pal: &TpPal, idx: usize) {
    let _ = idx;
    let c = Pos2::new(rect.right() - 2.0, rect.top() + 1.5);
    shadow_blob(
        painter,
        Rect::from_center_size(c + Vec2::new(0.0, 3.0), Vec2::splat(13.0)),
        7,
        7.0,
        pal.glow,
    );
    painter.circle_filled(c, 7.5, pal.primary);
    painter.text(
        c,
        egui::Align2::CENTER_CENTER,
        "✓",
        egui::FontId::proportional(9.5),
        Color32::WHITE,
    );
}

// ============================ 应用层接入 ============================

impl MarkdApp {
    /// 工具栏「标签」按钮：按上次选中的颜色插入 `[[…]]` 并打开背景色弹窗。
    pub(super) fn tag_toolbar_click(&mut self, anchor: egui::Rect, ctx: &egui::Context) {
        let choice = TagChoice::from_config(&self.config.tag_color);
        let suffix = choice.suffix();
        let Some(info) = editor::insert_wiki_tag(&mut self.doc, &mut self.editor, &suffix) else {
            self.status = "当前块不支持插入标签".to_string();
            return;
        };
        self.on_changed();
        let now = ctx.input(|i| i.time);
        self.tag_pop.open_at(
            anchor,
            Some(TagTarget {
                block: info.block,
                ordinal: info.ordinal,
            }),
            true,
            info.wrapped,
            choice,
            now,
        );
        self.status = if info.wrapped {
            "已插入标签，点击色块设置背景".to_string()
        } else {
            "已插入标签 [[]]，输入内容后点击色块设置背景".to_string()
        };
        ctx.request_repaint();
    }

    /// 渲染态点击已有标签：弹出背景色弹窗（光标已由 `Action::Caret` 放进标签里显露源码）。
    pub(super) fn open_tag_popup_for(
        &mut self,
        block: usize,
        ordinal: usize,
        spec: Option<&str>,
        rect: egui::Rect,
        ctx: &egui::Context,
    ) {
        let choice = TagChoice::from_spec(spec);
        let now = ctx.input(|i| i.time);
        self.tag_pop.open_at(
            rect,
            Some(TagTarget { block, ordinal }),
            false,
            false,
            choice,
            now,
        );
        // 打开弹窗时保持编辑区焦点（光标仍在标签里，源码可见）。
        self.editor.focus_req = Some(self.editor.active);
        ctx.request_repaint();
    }

    /// 每帧在 CentralPanel 之后绘制标签弹窗并处理改色 / 关闭。
    pub(super) fn tag_popup_overlay(&mut self, ctx: &egui::Context) {
        if self.home || !self.config.show_toolbar || self.fullscreen {
            if self.tag_pop.is_open() {
                self.tag_pop.force_close();
            }
            return;
        }
        if !self.tag_pop.open {
            return;
        }
        let out = show(
            ctx,
            &self.theme,
            &mut self.tag_pop,
            &mut self.doc,
            &mut self.editor,
            &mut self.config,
        );
        if let Some(s) = out.status {
            self.status = s;
            self.on_changed();
        }
        if out.focus_editor {
            self.editor.focus_req = Some(self.editor.active);
        }
    }
}
