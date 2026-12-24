//! 格式工具条轻提示浮层（对齐参考网页 `#mdTip`）。
//!
//! 交互口径：鼠标停在同一按钮上 130ms 后显示；换按钮重新计时；按下 / 点击 /
//! 滚动 / Esc / 移出按钮立即收起，并且被按下的那个按钮在鼠标离开前不再弹出。
//! 浮层只画在 `Order::Tooltip` 图层上，不注册交互控件，不会拦截鼠标事件。

use super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_inset_top_highlight,
    paint_vertical_gradient_rounded,
};
use egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, FontFamily, FontId, Id, Key, LayerId,
    Order, Pos2, Rect, Response, Stroke, Vec2,
};
use std::sync::Arc;

const STATE_ID: &str = "markd_toolbar_tip_state_v1";
const MAIN_LAYER: &str = "markd_toolbar_tip_layer_main";
const FADE_LAYER: &str = "markd_toolbar_tip_layer_fade";
const SHOW_DELAY: f64 = 0.13;
const ENTRY_TOTAL: f32 = 0.72;
const FADE_TOTAL: f32 = 0.30;

#[derive(Clone)]
struct HoverInfo {
    id: Id,
    text: String,
    anchor: Rect,
    since: f64,
    frame: u64,
}

#[derive(Clone)]
struct ShownInfo {
    id: Id,
    text: String,
    anchor: Rect,
    shown_at: f64,
}

#[derive(Clone)]
struct Fading {
    shown: ShownInfo,
    at: f64,
}

#[derive(Clone, Default)]
struct TipState {
    hover: Option<HoverInfo>,
    shown: Option<ShownInfo>,
    fading: Option<Fading>,
    suppress: Option<(Id, Rect)>,
    last_screen: Option<Rect>,
}

fn load(ctx: &Context) -> TipState {
    ctx.data(|d| d.get_temp::<TipState>(Id::unique(STATE_ID)))
        .unwrap_or_default()
}

fn store(ctx: &Context, state: TipState) {
    ctx.data_mut(|d| d.insert_temp(Id::unique(STATE_ID), state));
}

fn hide_active(state: &mut TipState, now: f64) {
    state.hover = None;
    if let Some(shown) = state.shown.take() {
        state.fading = Some(Fading { shown, at: now });
    }
}

/// 挂到工具条按钮上：替代 egui 默认的 `on_hover_text`，保持手型光标与自定义浮层。
pub(super) fn attach(ctx: &Context, resp: Response, anchor: Rect, text: &str) -> Response {
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if text.trim().is_empty() {
        return resp;
    }
    let frame = ctx.cumulative_frame_nr();
    let now = ctx.input(|i| i.time);
    let any_down = ctx.input(|i| i.pointer.any_down());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on() || resp.clicked() || (any_down && hovered);

    let mut state = load(ctx);
    if pressed {
        // 参考页 pointerdown：隐藏并 suppress 当前按钮，直到鼠标移出它。
        state.suppress = Some((resp.id, anchor));
        hide_active(&mut state, now);
    } else if hovered {
        queue_hover(&mut state, resp.id, anchor, text, now, frame);
    } else {
        leave_button(&mut state, resp.id, now);
    }
    store(ctx, state);
    resp
}

fn queue_hover(state: &mut TipState, id: Id, anchor: Rect, text: &str, now: f64, frame: u64) {
    if let Some((suppress_id, _)) = state.suppress {
        if suppress_id == id {
            // 按下后仍停在原按钮上：保持隐藏，不开始 130ms 计时。
            return;
        }
        // 鼠标已经移到其它按钮：参考页 mouseout 会清掉旧按钮的 suppress。
        state.suppress = None;
    }

    if let Some(hover) = state.hover.as_ref() {
        if hover.id == id {
            let text_changed = hover.text != text;
            let hover = state.hover.as_mut().unwrap();
            hover.anchor = anchor;
            hover.frame = frame;
            if text_changed {
                hover.text = text.to_owned();
                hover.since = now;
                if let Some(shown) = state.shown.take() {
                    state.fading = Some(Fading { shown, at: now });
                }
            }
            return;
        }
        // 换按钮：旧按钮的浮层收起，新按钮重新计 130ms。
        state.hover = None;
        if let Some(shown) = state.shown.take() {
            state.fading = Some(Fading { shown, at: now });
        }
    }

    state.hover = Some(HoverInfo {
        id,
        text: text.to_owned(),
        anchor,
        since: now,
        frame,
    });
}

fn leave_button(state: &mut TipState, id: Id, now: f64) {
    if state.suppress.as_ref().is_some_and(|(sid, _)| *sid == id) {
        state.suppress = None;
    }
    if state.hover.as_ref().is_some_and(|h| h.id == id) {
        state.hover = None;
    }
    if state.shown.as_ref().is_some_and(|s| s.id == id) {
        if let Some(shown) = state.shown.take() {
            state.fading = Some(Fading { shown, at: now });
        }
    }
}

/// 每帧末尾调用一次：推进 130ms 延迟、处理收起并绘制浮层。
pub(super) fn show(ctx: &Context) {
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    let scrolled = ctx.input(|i| {
        i.smooth_scroll_delta().length_sq() > 0.0 || (i.zoom_delta() - 1.0).abs() > 1e-3
    });
    let screen = ctx.viewport_rect();

    let mut state = load(ctx);

    // suppress 按钮的鼠标已经移开（没有触发它的 attach 时也能自愈）。
    if let Some((_, anchor)) = state.suppress {
        if pointer.is_none_or(|p| !anchor.expand(2.0).contains(p)) {
            state.suppress = None;
        }
    }

    // 上一帧还在 hover 的按钮本帧没有被 queue（鼠标移到空白 / 其它区域）。
    if state.hover.as_ref().is_some_and(|h| h.frame != frame) {
        hide_active(&mut state, now);
    }

    let resized = state.last_screen.is_some_and(|s| {
        (s.width() - screen.width()).abs() > 0.5 || (s.height() - screen.height()).abs() > 0.5
    });
    if escape || scrolled || resized {
        let suppress_anchor = state
            .hover
            .as_ref()
            .map(|h| (h.id, h.anchor))
            .or_else(|| state.shown.as_ref().map(|s| (s.id, s.anchor)));
        if let Some((id, anchor)) = suppress_anchor {
            state.suppress = Some((id, anchor));
        }
        hide_active(&mut state, now);
    }
    state.last_screen = Some(screen);

    // 130ms 延迟到点：记录入场起始时间并开始动画。
    let mut just_shown = None;
    if let Some(hover) = state.hover.as_ref() {
        if state.shown.is_none() && now - hover.since >= SHOW_DELAY {
            just_shown = Some(ShownInfo {
                id: hover.id,
                text: hover.text.clone(),
                anchor: hover.anchor,
                shown_at: now,
            });
        }
    }
    if let Some(shown) = just_shown {
        state.shown = Some(shown);
    }
    if state
        .fading
        .as_ref()
        .is_some_and(|f| ((now - f.at) as f32) >= FADE_TOTAL)
    {
        state.fading = None;
    }

    let active = state.shown.clone();
    let fading = state.fading.clone();
    let pending = state.hover.is_some() && state.shown.is_none();
    store(ctx, state);

    let mut needs_repaint = pending;
    if let Some(shown) = active.as_ref() {
        let elapsed = (now - shown.shown_at) as f32;
        if elapsed < ENTRY_TOTAL {
            needs_repaint = true;
        }
        paint_tip(ctx, shown, elapsed, false, screen);
    }
    if let Some(fade) = fading.as_ref() {
        let elapsed = (now - fade.at) as f32;
        if elapsed < FADE_TOTAL {
            needs_repaint = true;
        }
        paint_tip(ctx, &fade.shown, elapsed, true, screen);
    }
    if needs_repaint {
        ctx.request_repaint();
    }
}

// ───────────────────────────── 文案解析 ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct TipInfo {
    label: String,
    keys: Vec<String>,
    desc: String,
}

fn is_key_combo(inner: &str) -> bool {
    if inner.is_empty() {
        return false;
    }
    // 参考页 KEY_RE 只收字母数字与 `+`；这里额外允许 `/`，兼容本项目的
    // “Cmd/Ctrl+K” 写法，仍渲染成同一枚键帽。
    inner
        .split('+')
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '/'))
}

fn parse_tip(raw: &str) -> TipInfo {
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut label = text.clone();
    let mut keys: Vec<String> = Vec::new();
    let mut desc = String::new();

    // 匹配 `^(.*?)\s*[（(]([^()（）]+)[)）]\s*(?:[；;]\s*(.*))?$`，按参考页对
    // 括号内容做键位校验；第一个能完整匹配的括号对生效。
    let opens: Vec<(usize, char)> = text
        .char_indices()
        .filter(|(_, c)| *c == '(' || *c == '（')
        .collect();
    'outer: for (open_idx, open_ch) in opens {
        let open_len = open_ch.len_utf8();
        let close_ch = if open_ch == '（' { '）' } else { ')' };
        let after_open = &text[open_idx + open_len..];
        let Some(rel_close) = after_open.find(close_ch) else {
            continue;
        };
        let close_idx = open_idx + open_len + rel_close;
        let inner = text[open_idx + open_len..close_idx].trim();
        if inner.is_empty() || inner.chars().any(|c| matches!(c, '(' | ')' | '（' | '）')) {
            continue;
        }
        let rest = text[close_idx + close_ch.len_utf8()..].trim();
        if !rest.is_empty() && !(rest.starts_with(';') || rest.starts_with('；')) {
            continue;
        }
        if !is_key_combo(inner) {
            continue;
        }
        let before = text[..open_idx].trim();
        label = if before.is_empty() {
            text.clone()
        } else {
            before.to_owned()
        };
        keys = inner
            .split('+')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        desc = rest
            .trim_start_matches(|c| c == ';' || c == '；')
            .trim()
            .to_owned();
        break 'outer;
    }

    if keys.is_empty() && desc.is_empty() {
        // 参考页 fallback：/\s+[·•]\s+|：/ 的第一个匹配。
        let mut found: Option<(usize, usize)> = None;
        for pat in [" · ", " • ", "："] {
            if let Some(i) = text.find(pat) {
                if i > 0 && found.is_none_or(|(best, _)| i < best) {
                    found = Some((i, i + pat.len()));
                }
            }
        }
        if let Some((split, desc_start)) = found {
            let left = text[..split].trim();
            let right = text[desc_start..].trim();
            if !left.is_empty() {
                label = left.to_owned();
                desc = right.to_owned();
            }
        }
    }

    TipInfo { label, keys, desc }
}

// ───────────────────────────── 主题色板 ─────────────────────────────

#[derive(Clone, Copy)]
struct TipPalette {
    top: Color32,
    bottom: Color32,
    border: Color32,
    text: Color32,
    sub: Color32,
    kbd_bg: Color32,
    kbd_border: Color32,
    kbd_text: Color32,
    mark1: Color32,
    mark2: Color32,
    key_shadow: Color32,
    key_inset: Color32,
    card_shadow_1: Color32,
    card_shadow_2: Color32,
    card_glow: Color32,
    card_inset: Color32,
    sheen: Color32,
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn palette(dark: bool) -> TipPalette {
    if dark {
        TipPalette {
            top: Color32::from_rgb(0x1e, 0x22, 0x3c),
            bottom: Color32::from_rgb(0x17, 0x1a, 0x2f),
            border: rgba(139, 147, 255, 0.26),
            text: Color32::from_rgb(0xee, 0xf0, 0xff),
            sub: Color32::from_rgb(0xa7, 0xb0, 0xcf),
            kbd_bg: rgba(139, 147, 255, 0.12),
            kbd_border: rgba(139, 147, 255, 0.24),
            kbd_text: Color32::from_rgb(0xc7, 0xcd, 0xff),
            mark1: Color32::from_rgb(0x8b, 0x93, 0xff),
            mark2: Color32::from_rgb(0xc4, 0xb5, 0xfd),
            key_shadow: rgba(0, 0, 0, 0.25),
            key_inset: rgba(255, 255, 255, 0.09),
            card_shadow_1: rgba(0, 0, 0, 0.32),
            card_shadow_2: rgba(0, 0, 0, 0.62),
            card_glow: rgba(139, 147, 255, 0.55),
            card_inset: rgba(255, 255, 255, 0.05),
            sheen: rgba(139, 147, 255, 0.18),
        }
    } else {
        TipPalette {
            top: Color32::from_rgb(0xfd, 0xfd, 0xfe),
            bottom: Color32::from_rgb(0xf8, 0xf8, 0xff),
            border: rgba(99, 102, 241, 0.24),
            text: Color32::from_rgb(0x1b, 0x22, 0x33),
            sub: Color32::from_rgb(0x6b, 0x74, 0x8d),
            kbd_bg: rgba(99, 102, 241, 0.075),
            kbd_border: rgba(99, 102, 241, 0.18),
            kbd_text: Color32::from_rgb(0x54, 0x57, 0xd6),
            mark1: Color32::from_rgb(0x63, 0x66, 0xf1),
            mark2: Color32::from_rgb(0xa7, 0x8b, 0xfa),
            key_shadow: rgba(30, 36, 80, 0.06),
            key_inset: rgba(255, 255, 255, 0.65),
            card_shadow_1: rgba(22, 30, 74, 0.05),
            card_shadow_2: rgba(54, 60, 148, 0.32),
            card_glow: Color32::TRANSPARENT,
            card_inset: rgba(255, 255, 255, 0.85),
            sheen: rgba(255, 255, 255, 0.48),
        }
    }
}

// ───────────────────────────── 缓动曲线 ─────────────────────────────

fn bezier_axis(s: f32, a: f32, b: f32) -> f32 {
    let inv = 1.0 - s;
    3.0 * inv * inv * s * a + 3.0 * inv * s * s * b + s * s * s
}

/// CSS `cubic-bezier(x1,y1,x2,y2)`：x 轴二分求参数，再回代 y（允许 y 过冲）。
fn cubic_bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..18 {
        let mid = (lo + hi) * 0.5;
        if bezier_axis(mid, x1, x2) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier_axis((lo + hi) * 0.5, y1, y2)
}

fn ease(t: f32) -> f32 {
    cubic_bezier(t, 0.25, 0.1, 0.25, 1.0)
}

fn ease_out(t: f32) -> f32 {
    cubic_bezier(t, 0.0, 0.0, 0.58, 1.0)
}

fn spring(t: f32) -> f32 {
    cubic_bezier(t, 0.34, 1.56, 0.64, 1.0)
}

// ───────────────────────────── 布局与绘制 ─────────────────────────────

struct KeyCap {
    text: String,
    width: f32,
}

struct TipContent {
    size: Vec2,
    row_h: f32,
    label: Arc<egui::Galley>,
    label_w: f32,
    keys: Vec<KeyCap>,
    plus: Option<Arc<egui::Galley>>,
    plus_w: f32,
    desc: Option<Arc<egui::Galley>>,
}

fn layout_job(
    text: &str,
    font: FontId,
    color: Color32,
    line_height: f32,
    max_w: f32,
    spacing: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap = egui::text::TextWrapping {
        max_width: max_w,
        ..Default::default()
    };
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            line_height: Some(line_height),
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job
}

fn build_content(ctx: &Context, info: &TipInfo, pal: &TipPalette, screen: Rect) -> TipContent {
    let label_font = FontId::new(12.0, FontFamily::Name("markd-bold".into()));
    let desc_font = FontId::new(10.75, FontFamily::Proportional);
    let key_font = FontId::new(10.0, FontFamily::Name("markd-code-bold".into()));
    let plus_font = FontId::new(10.0, FontFamily::Proportional);

    let max_card_w = 360.0_f32.min(screen.width() - 16.0).max(24.0);
    let max_content = (max_card_w - 24.0).max(8.0);

    let label_nat = ctx.fonts_mut(|f| {
        f.layout_job(layout_job(
            &info.label,
            label_font.clone(),
            pal.text,
            16.2,
            f32::INFINITY,
            0.12,
        ))
    });
    let keys: Vec<KeyCap> = info
        .keys
        .iter()
        .map(|key| {
            let text_w = ctx
                .fonts_mut(|f| f.layout_no_wrap(key.clone(), key_font.clone(), pal.kbd_text))
                .size()
                .x;
            KeyCap {
                text: key.clone(),
                width: (text_w + 10.0 + 2.0).max(19.0),
            }
        })
        .collect();
    let plus = if keys.len() > 1 {
        Some(ctx.fonts_mut(|f| f.layout_no_wrap("+".to_owned(), plus_font.clone(), pal.sub)))
    } else {
        None
    };
    let plus_w = plus.as_ref().map(|g| g.size().x + 2.0).unwrap_or(0.0);
    let keys_w = if keys.is_empty() {
        0.0
    } else {
        keys.iter().map(|k| k.width).sum::<f32>() + (keys.len() - 1) as f32 * (plus_w + 6.0)
    };
    let desc_nat = if info.desc.is_empty() {
        0.0
    } else {
        let text_w = ctx
            .fonts_mut(|f| {
                f.layout_job(layout_job(
                    &info.desc,
                    desc_font.clone(),
                    pal.sub,
                    16.6625,
                    f32::INFINITY,
                    0.0,
                ))
            })
            .size()
            .x;
        (12.0 + text_w).min(330.0)
    };
    let row_nat = 12.0
        + label_nat.size().x
        + if keys.is_empty() {
            0.0
        } else {
            8.0 + 1.0 + keys_w
        };
    let content_nat = row_nat.max(desc_nat).max(1.0);
    let content_w = content_nat.min(max_content);

    let label_wrap =
        (content_w - 12.0 - if keys.is_empty() { 0.0 } else { 9.0 + keys_w }).max(16.0);
    let label = ctx.fonts_mut(|f| {
        f.layout_job(layout_job(
            &info.label,
            label_font.clone(),
            pal.text,
            16.2,
            label_wrap,
            0.12,
        ))
    });
    // flex 子项被压缩时盒子宽度等于可用宽度（即使最后一行不满），键帽仍贴着
    // 标题盒右缘排布。
    let label_w = if label_nat.size().x > label_wrap {
        label_wrap
    } else {
        label.size().x
    };

    let desc = if info.desc.is_empty() {
        None
    } else {
        let wrap = (content_w - 12.0).min(318.0).max(16.0);
        Some(ctx.fonts_mut(|f| {
            f.layout_job(layout_job(
                &info.desc,
                desc_font.clone(),
                pal.sub,
                16.6625,
                wrap,
                0.0,
            ))
        }))
    };
    let desc_h = desc.as_ref().map(|g| g.size().y).unwrap_or(0.0);

    let row_h = 15.0_f32
        .max(label.size().y)
        .max(if keys.is_empty() { 0.0 } else { 19.0 });
    let desc_block = if desc.is_some() { 5.0 + desc_h } else { 0.0 };
    // border 1×2 + padding 9×2 + padding 10/12 + 内容宽。
    let size = Vec2::new(content_w + 24.0, 9.0 + row_h + desc_block + 9.0 + 2.0);

    TipContent {
        size,
        row_h,
        label,
        label_w,
        keys,
        plus,
        plus_w,
        desc,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    left: f32,
    top: f32,
    above: bool,
    arrow_x: f32,
}

/// 参考页 `place(btn)`：默认下方 10px，放不下且上方有空间时翻到上方；
/// 整体夹在屏幕 [8, 视口-8] 内，箭头 x 夹在 [16, 宽度-16]。
fn place(anchor: Rect, tip_size: Vec2, screen: Rect) -> Placement {
    let vw = screen.width();
    let vh = screen.height();
    let gap = 10.0;
    let tw = tip_size.x;
    let th = tip_size.y;
    let above = anchor.bottom() + gap + th > vh - 10.0 && anchor.top() - gap - th > 10.0;
    let raw_top = if above {
        anchor.top() - gap - th
    } else {
        anchor.bottom() + gap
    };
    let top = raw_top.max(8.0).min((vh - th - 8.0).max(8.0)).round();
    let left = (anchor.center().x - tw * 0.5)
        .max(8.0)
        .min((vw - tw - 8.0).max(8.0))
        .round();
    let arrow_x = (anchor.center().x - left)
        .clamp(16.0, (tw - 16.0).max(16.0))
        .round();
    Placement {
        left,
        top,
        above,
        arrow_x,
    }
}

fn paint_shadow(
    painter: &egui::Painter,
    rect: Rect,
    radius: u8,
    color: Color32,
    offset_y: f32,
    blur: f32,
) {
    if color.a() == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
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

fn paint_horizontal_glow_line(painter: &egui::Painter, rect: Rect, center: Color32) {
    if rect.width() <= 2.0 || rect.height() <= 0.0 {
        return;
    }
    let transparent = center.gamma_multiply(0.0);
    let x0 = rect.left();
    let xm = rect.center().x;
    let x1 = rect.right();
    let y0 = rect.top();
    let y1 = rect.bottom();
    let mut mesh = egui::Mesh::default();
    for (p, c) in [
        (egui::pos2(x0, y0), transparent),
        (egui::pos2(xm, y0), center),
        (egui::pos2(x1, y0), transparent),
        (egui::pos2(x0, y1), transparent),
        (egui::pos2(xm, y1), center),
        (egui::pos2(x1, y1), transparent),
    ] {
        mesh.vertices.push(egui::epaint::Vertex::untextured(p, c));
    }
    mesh.indices = vec![0, 1, 3, 3, 1, 4, 1, 2, 4, 4, 2, 5];
    painter.add(egui::Shape::mesh(mesh));
}

/// 105° 斜向扫光：高光中心从 -70% 扫到 170%，透明边到高亮中心再到透明边。
fn paint_sheen(painter: &egui::Painter, card: Rect, progress: f32, color: Color32) {
    if progress <= 0.0 || progress >= 1.0 {
        return;
    }
    let w = card.width();
    let xfer = ease_out(progress);
    let opacity = if progress < 0.25 {
        ease_out(progress / 0.25)
    } else {
        1.0 - ease_out((progress - 0.25) / 0.75)
    };
    let center_x = card.left() + (-0.70 + 2.40 * xfer) * w;
    let half = 0.16 * w;
    let slope = -0.268; // 105deg 渐变带的竖直倾斜（dx/dy）
    let y_top = card.top();
    let y_bot = card.bottom();
    let y_mid = card.center().y;
    let center_at = |y: f32| center_x + slope * (y - y_mid);
    let edge_col = color.gamma_multiply(0.0);
    let core_col = color.gamma_multiply(opacity);
    let mut mesh = egui::Mesh::default();
    for y in [y_top, y_bot] {
        let cx = center_at(y);
        mesh.vertices.push(egui::epaint::Vertex::untextured(
            egui::pos2(cx - half, y),
            edge_col,
        ));
        mesh.vertices.push(egui::epaint::Vertex::untextured(
            egui::pos2(cx, y),
            core_col,
        ));
        mesh.vertices.push(egui::epaint::Vertex::untextured(
            egui::pos2(cx + half, y),
            edge_col,
        ));
    }
    // 顶点：上排 0/1/2，下排 3/4/5。
    mesh.indices = vec![0, 1, 3, 3, 1, 4, 1, 2, 4, 4, 2, 5];
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_arrow(painter: &egui::Painter, card: Rect, arrow_x: f32, above: bool, pal: &TipPalette) {
    let center = Pos2::new(
        card.left() + arrow_x,
        if above { card.bottom() } else { card.top() },
    );
    // 10×10 方形旋转 45°：对角线一半 = 5√2。
    let d = 5.0_f32 * std::f32::consts::SQRT_2;
    let pts = vec![
        Pos2::new(center.x, center.y - d),
        Pos2::new(center.x + d, center.y),
        Pos2::new(center.x, center.y + d),
        Pos2::new(center.x - d, center.y),
    ];
    // 下方提示的箭头用卡片顶部色，上方提示用底部色；边框先画，卡片会盖住内半边。
    let fill = if above { pal.bottom } else { pal.top };
    painter.add(egui::Shape::convex_polygon(
        pts.clone(),
        fill,
        Stroke::new(1.0, pal.border),
    ));
}

fn paint_keycap(
    root: &egui::Painter,
    rect: Rect,
    key: &KeyCap,
    pal: &TipPalette,
    opacity: f32,
    text_scale: f32,
) {
    if opacity <= 0.001 {
        return;
    }
    let mut p = root.clone();
    p.multiply_opacity(opacity);
    paint_shadow(&p, rect, 5, pal.key_shadow, 1.0, 2.0);
    paint_crisp_rounded_fill(&p, rect, 5, pal.kbd_bg);
    paint_crisp_rounded_stroke(&p, rect, 5, 1.0, pal.kbd_border);
    paint_inset_top_highlight(&p, rect, 5, pal.key_inset);
    let font = FontId::new(
        10.0 * text_scale,
        FontFamily::Name("markd-code-bold".into()),
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        &key.text,
        font,
        pal.kbd_text,
    );
}

fn paint_tip(ctx: &Context, shown: &ShownInfo, elapsed: f32, fading: bool, screen: Rect) {
    let dark = ctx.style_of(ctx.theme()).visuals.dark_mode;
    let pal = palette(dark);
    let info = parse_tip(&shown.text);
    if info.label.is_empty() && info.keys.is_empty() && info.desc.is_empty() {
        return;
    }
    let content = build_content(ctx, &info, &pal, screen);
    let placement = place(shown.anchor, content.size, screen);
    let card = Rect::from_min_size(Pos2::new(placement.left, placement.top), content.size);

    let dir = if placement.above { 1.0 } else { -1.0 };
    let (root_opacity, scale, dy, child_elapsed) = if fading {
        let op = 1.0 - ease((elapsed / 0.16).clamp(0.0, 1.0));
        let k = spring((elapsed / 0.26).clamp(0.0, 1.0));
        (op, 1.0 - 0.06 * k, dir * 6.0 * k, ENTRY_TOTAL)
    } else {
        let op = ease((elapsed / 0.16).clamp(0.0, 1.0));
        let k = spring((elapsed / 0.26).clamp(0.0, 1.0));
        (op, 0.94 + 0.06 * k, dir * 6.0 * (1.0 - k), elapsed)
    };
    if root_opacity <= 0.001 {
        return;
    }

    let layer_id = LayerId::new(
        Order::Tooltip,
        Id::unique(if fading { FADE_LAYER } else { MAIN_LAYER }),
    );
    let mut root = ctx.layer_painter(layer_id).with_clip_rect(screen);
    root.set_opacity(root_opacity);

    // 卡片投影（参考页浅/深两套）。
    paint_shadow(&root, card, 12, pal.card_shadow_1, 2.0, 4.0);
    paint_shadow(
        &root,
        card.shrink(8.0),
        (12.0 - 8.0) as u8,
        pal.card_shadow_2,
        10.0,
        24.0,
    );
    if dark {
        paint_shadow(&root, card.shrink(14.0), 0, pal.card_glow, 0.0, 26.0);
    }

    paint_arrow(&root, card, placement.arrow_x, placement.above, &pal);

    // 卡片本体：纵向渐变 + 1px 描边。
    paint_vertical_gradient_rounded(&root, card, 12, pal.top, pal.bottom);
    paint_crisp_rounded_stroke(&root, card, 12, 1.0, pal.border);
    paint_inset_top_highlight(&root, card, 12, pal.card_inset);

    // ::before 顶部彩色高光线（left/right 14, top 0, height 1）。
    let line_rect = Rect::from_min_size(
        Pos2::new(card.left() + 15.0, card.top() + 1.0),
        Vec2::new((card.width() - 30.0).max(0.0), 1.0),
    );
    let line_color = rgba(pal.mark2.r(), pal.mark2.g(), pal.mark2.b(), 0.68 * 0.9);
    paint_horizontal_glow_line(&root, line_rect, line_color);

    // ::after 扫光：入场 0.03s 后 0.58s 扫过，仅入场播放。
    if !fading {
        let p = ((elapsed - 0.03) / 0.58).clamp(0.0, 1.0);
        if elapsed > 0.03 && p < 1.0 {
            // 缩进 4px 的可视区完全落在 12px 圆角以内，避免扫光从直角角落漏出。
            let sheen_painter = root.with_clip_rect(card.shrink(4.0));
            paint_sheen(&sheen_painter, card, p, pal.sheen);
        }
    } else if elapsed <= 0.0 {
        // 无入场扫光。
    }

    // 内容区：border 1 + padding 10/12/9。
    let inner_left = card.left() + 11.0;
    let inner_top = card.top() + 10.0;
    let row_mid = inner_top + content.row_h * 0.5;

    // 左侧渐变竖条：opacity .16s ease，scaleY .28s spring .02s。
    let mark_op = ease((child_elapsed / 0.16).clamp(0.0, 1.0));
    let mark_k = spring(((child_elapsed - 0.02) / 0.28).clamp(0.0, 1.0));
    let mark_h = 15.0 * (0.35 + 0.65 * mark_k);
    if mark_op > 0.001 {
        let mark_rect =
            Rect::from_center_size(Pos2::new(inner_left + 2.0, row_mid), Vec2::new(4.0, mark_h));
        let mut mp = root.clone();
        mp.multiply_opacity(mark_op);
        let glow = rgba(pal.mark2.r(), pal.mark2.g(), pal.mark2.b(), 0.58);
        paint_shadow(&mp, mark_rect, 4, glow, 0.0, 10.0);
        paint_vertical_gradient_rounded(&mp, mark_rect, 4, pal.mark1, pal.mark2);
    }

    // 标题（12px 粗体，1.35 行高，纵向居中）。
    let label_pos = Pos2::new(
        inner_left + 12.0,
        inner_top + (content.row_h - content.label.size().y) * 0.5,
    );
    root.galley(label_pos, content.label.clone(), pal.text);

    // 快捷键键帽：按 nth-of-type 的 0/.04/.08/.12 秒依次弹入。
    if !content.keys.is_empty() {
        let keys_top = inner_top + (content.row_h - 19.0) * 0.5;
        let keys_left = inner_left + 12.0 + content.label_w + 9.0;
        let mut x = keys_left;
        for (i, key) in content.keys.iter().enumerate() {
            if i > 0 {
                x += 3.0;
                if let Some(plus) = content.plus.as_ref() {
                    let plus_gal = plus.clone();
                    let y = keys_top + 9.5;
                    let mut pp = root.clone();
                    pp.multiply_opacity(0.55);
                    pp.galley(
                        Pos2::new(x + 1.0, y - plus_gal.size().y * 0.5),
                        plus_gal,
                        pal.sub,
                    );
                }
                x += content.plus_w + 3.0;
            }
            let delay = match i {
                1 => 0.04,
                2 => 0.08,
                3 => 0.12,
                _ => 0.0,
            };
            let key_op = ease(((child_elapsed - delay) / 0.18).clamp(0.0, 1.0));
            let key_k = spring(((child_elapsed - delay) / 0.24).clamp(0.0, 1.0));
            let kscale = 0.9 + 0.1 * key_k;
            let final_rect =
                Rect::from_min_size(Pos2::new(x, keys_top), Vec2::new(key.width, 19.0));
            let animated_rect = Rect::from_center_size(
                final_rect.center() + Vec2::new(0.0, 3.0 * (1.0 - key_k)),
                final_rect.size() * kscale,
            );
            paint_keycap(&root, animated_rect, key, &pal, key_op, kscale);
            x += key.width;
        }
    }

    // 说明文字：padding-left 12，0.03s 延迟淡入并上移 3px。
    if let Some(desc) = content.desc.as_ref() {
        let desc_op = ease(((child_elapsed - 0.03) / 0.18).clamp(0.0, 1.0));
        let desc_k = ease(((child_elapsed - 0.03) / 0.22).clamp(0.0, 1.0));
        let desc_pos = Pos2::new(
            inner_left + 12.0,
            inner_top + content.row_h + 5.0 + 3.0 * (1.0 - desc_k),
        );
        if desc_op > 0.001 {
            let mut dp = root.clone();
            dp.multiply_opacity(desc_op);
            dp.galley(desc_pos, desc.clone(), pal.sub);
        }
    }

    // 整体入场：围绕箭头中心缩放 .94→1 并从 ±6px 滑入。
    let origin = Pos2::new(
        card.left() + placement.arrow_x,
        if placement.above {
            card.bottom()
        } else {
            card.top()
        },
    );
    let transform =
        egui::emath::TSTransform::new(origin.to_vec2() * (1.0 - scale) + Vec2::new(0.0, dy), scale);
    if transform != egui::emath::TSTransform::IDENTITY {
        ctx.transform_layer_shapes_after_rounding(layer_id, transform);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tip_separates_label_keys_and_desc() {
        let a = parse_tip("加粗  (Ctrl+B)");
        assert_eq!(
            a,
            TipInfo {
                label: "加粗".into(),
                keys: vec!["Ctrl".into(), "B".into()],
                desc: String::new(),
            }
        );
        let b = parse_tip("下划线  (Ctrl+U)；颜色可在设置中调整");
        assert_eq!(b.label, "下划线");
        assert_eq!(b.keys, vec!["Ctrl".to_owned(), "U".to_owned()]);
        assert_eq!(b.desc, "颜色可在设置中调整");
        let c = parse_tip("AI 助手 · 智能写作");
        assert_eq!(c.label, "AI 助手");
        assert!(c.keys.is_empty());
        assert_eq!(c.desc, "智能写作");
        let d = parse_tip("折叠正文：仅保留所有标题");
        assert_eq!(d.label, "折叠正文");
        assert_eq!(d.desc, "仅保留所有标题");
        let e = parse_tip("插入超链接 (Cmd/Ctrl+K)");
        assert_eq!(e.label, "插入超链接");
        assert_eq!(e.keys, vec!["Cmd/Ctrl".to_owned(), "K".to_owned()]);
    }

    #[test]
    fn parse_tip_falls_back_to_whole_label_when_not_keys() {
        let t = parse_tip("网格（当前视图）");
        assert_eq!(t.label, "网格（当前视图）");
        assert!(t.keys.is_empty());
        assert!(t.desc.is_empty());
    }

    #[test]
    fn place_flips_above_near_screen_bottom() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 700.0));
        let anchor = Rect::from_min_size(Pos2::new(200.0, 660.0), Vec2::new(64.0, 60.0));
        let p = place(anchor, Vec2::new(180.0, 50.0), screen);
        assert!(p.above);
        assert_eq!(p.top, 600.0);
        // 居中后被夹在屏幕 8px 边距内。
        let edge = Rect::from_min_size(Pos2::new(2.0, 100.0), Vec2::new(40.0, 36.0));
        let pe = place(edge, Vec2::new(180.0, 50.0), screen);
        assert_eq!(pe.left, 8.0);
        assert_eq!(pe.arrow_x, 16.0);
    }
}
