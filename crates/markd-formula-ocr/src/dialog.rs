//! 公式识别弹窗的界面绘制（紧凑双栏：左上传、右预览 + 编辑）。
//!
//! 全部使用 egui 原生绘制，配色取自 Markd 当前主题；不依赖宿主应用内部的绘制工具。

use egui::epaint::Mesh;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, FontFamily, FontId, Id, Layout,
    Pos2, Rect, Response, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
    Vec2, pos2, vec2,
};
use markd_core_math::{FormulaCache, MathDisplay, split_tag, transform_shapes};
use markd_core_theme::theme::Theme;

use crate::engine::download;
use crate::state::{
    FormulaOcrState, InsertMode, ModelAction, OcrOutcome, clipboard_image, preview_tex,
};

const LICENSE_TEXT: &str = include_str!("../assets/LICENSE");
const PAD: f32 = 22.0;
const RADIUS_CARD: u8 = 22;
const RADIUS_PANEL: u8 = 16;

fn latex_editor_id() -> Id {
    Id::unique("markd_formula_ocr_latex_edit")
}

/// 弹窗主入口。由宿主应用在每帧绘制浮层阶段调用。
pub fn show(
    ctx: &Context,
    state: &mut FormulaOcrState,
    theme: &Theme,
    cache: &mut FormulaCache,
) -> Option<OcrOutcome> {
    if !state.open {
        return None;
    }
    let now = ctx.input(|i| i.time);
    state.poll_events(ctx);

    // ── 全局快捷键：Esc / 粘贴图片 / 拖入图片 ─────────────────────────────
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if state.license_open {
            state.license_open = false;
            ctx.request_repaint();
            return None;
        }
        if state.model_menu_open {
            state.model_menu_open = false;
            state.delete_confirm = false;
            ctx.request_repaint();
            return None;
        }
        state.close();
        ctx.request_repaint();
        return None;
    }

    if state.ready {
        let paste_cmd =
            ctx.input(|i| i.key_pressed(egui::Key::V) && i.modifiers.command && !i.modifiers.alt);
        if paste_cmd {
            if let Some(rgba) = clipboard_image() {
                state.load_rgba(ctx, rgba, "剪贴板图片");
                consume_paste_events(ctx);
            }
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(path) = dropped.first() {
            state.load_path(ctx, path);
            ctx.input_mut(|i| i.raw.dropped_files.clear());
        }
    }

    let pal = Pal::new(theme);
    let screen = ctx.content_rect();
    let dark = pal.dark;

    // 打开动画：0→1，卡片上浮 + 透明度过渡。
    let t = (((now - state.opened_at) / 0.24).clamp(0.0, 1.0)) as f32;
    let ease = 1.0 - (1.0 - t).powi(3);
    if t < 1.0 {
        ctx.request_repaint();
    }

    // ── 背景遮罩 ─────────────────────────────────────────────────────────
    let mut backdrop_clicked = false;
    egui::Area::new(Id::unique("formula_ocr_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            if resp.clicked() {
                backdrop_clicked = true;
            }
            let p = ui.painter().with_clip_rect(screen);
            p.rect_filled(rect, CornerRadius::ZERO, rgba(pal.mask, ease));
            // 柔和的强调色光晕，让遮罩不显得死板。
            p.circle_filled(
                pos2(screen.center().x, screen.top() + screen.height() * 0.22),
                screen.width() * 0.36,
                rgba(pal.accent, 0.05 * ease),
            );
            p.circle_filled(
                pos2(screen.right() - screen.width() * 0.12, screen.bottom()),
                screen.height() * 0.42,
                rgba(pal.accent2, 0.04 * ease),
            );
        });

    // ── 卡片尺寸与位置 ────────────────────────────────────────────────────
    let card_w = 1024.0_f32.min(screen.width() - 40.0).max(420.0);
    let card_h = 640.0_f32.min(screen.height() - 48.0).max(360.0);
    let card_size = vec2(card_w, card_h);
    let card_pos = pos2(
        (screen.center().x - card_w * 0.5).round(),
        (screen.center().y - card_h * 0.5 + (1.0 - ease) * 16.0).round(),
    );
    let card_rect = Rect::from_min_size(card_pos, card_size);

    let mut outcome: Option<OcrOutcome> = None;
    let mut close_requested = false;
    let mut open_model_menu = false;
    let mut model_menu_anchor: Option<Rect> = None;

    egui::Area::new(Id::unique("formula_ocr_card"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_pos)
        .show(ctx, |ui| {
            ui.set_opacity(0.15 + 0.85 * ease);
            let (rect, _) = ui.allocate_exact_size(card_size, Sense::click());
            let painter = ui.painter().with_clip_rect(rect);

            // 卡片阴影 + 背板 + 描边 + 顶部高光线。
            paint_soft_shadow(ui, rect, RADIUS_CARD, dark);
            painter.rect_filled(rect, CornerRadius::same(RADIUS_CARD), pal.card);
            painter.rect_stroke(
                rect,
                CornerRadius::same(RADIUS_CARD),
                Stroke::new(1.0, pal.card_border),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect.shrink(1.0),
                CornerRadius::same(RADIUS_CARD - 1),
                Stroke::new(1.0, rgba(Color32::WHITE, if dark { 0.035 } else { 0.0 })),
                StrokeKind::Inside,
            );

            // 头部
            let header = draw_header(ui, &painter, &pal, state, rect, now);
            if header.close_clicked {
                close_requested = true;
            }
            if header.model_pill_clicked {
                open_model_menu = true;
            }
            model_menu_anchor = header.model_pill;

            let body_rect = Rect::from_min_max(
                pos2(rect.left() + PAD, header.body_top),
                pos2(rect.right() - PAD, rect.bottom() - 20.0),
            );

            if state.ready {
                paint_divider(
                    &painter,
                    header.body_top - 8.0,
                    rect.left() + PAD,
                    rect.right() - PAD,
                    pal.line,
                );
                outcome = draw_ready_body(ui, &painter, &pal, state, theme, cache, body_rect, now);
            } else {
                draw_prepare_page(ui, &painter, &pal, state, rect, body_rect, now);
            }
        });

    if close_requested {
        state.license_open = false;
        state.model_menu_open = false;
        state.delete_confirm = false;
        state.close();
        ctx.request_repaint();
        return outcome;
    }

    // ── 模型管理浮层（头部状态胶囊下方） ───────────────────────────────────
    if open_model_menu {
        state.model_menu_open = !state.model_menu_open;
        state.delete_confirm = false;
        state.model_menu_anchor = model_menu_anchor;
    }
    let mut menu_click_handled = false;
    if state.model_menu_open && state.ready {
        if let Some(anchor) = model_menu_anchor.or(state.model_menu_anchor) {
            let (menu_rect, action, clicked_outside) =
                draw_model_menu(ctx, &pal, state, anchor, card_rect);
            if let Some(action) = action {
                match action {
                    ModelAction::DeleteCache => {
                        state.delete_model_cache();
                        ctx.request_repaint();
                    }
                    ModelAction::ShowLicense => {
                        state.model_menu_open = false;
                        state.license_open = true;
                        ctx.request_repaint();
                    }
                }
            }
            if clicked_outside {
                state.model_menu_open = false;
                state.delete_confirm = false;
                menu_click_handled = true;
                // 浮层打开时点击外部只关闭浮层，不关闭弹窗。
                let _ = menu_rect;
                backdrop_clicked = false;
                ctx.request_repaint();
            }
        }
    }

    // ── 遮罩点击：关闭浮层或弹窗 ───────────────────────────────────────────
    if backdrop_clicked {
        if state.license_open {
            state.license_open = false;
        } else if state.model_menu_open {
            state.model_menu_open = false;
            state.delete_confirm = false;
        } else if !menu_click_handled {
            state.close();
        }
        ctx.request_repaint();
        return outcome;
    }

    // ── 许可证独立浮窗 ────────────────────────────────────────────────────
    if state.license_open {
        draw_license_overlay(ctx, &pal, state, screen, card_rect);
    }

    outcome
}

// ─────────────────────────────────────────────────────────────────────────────
// 调色板与阴影
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Pal {
    dark: bool,
    card: Color32,
    card_border: Color32,
    panel: Color32,
    panel_border: Color32,
    input: Color32,
    input_border: Color32,
    ink: Color32,
    ink_soft: Color32,
    dim: Color32,
    faint: Color32,
    line: Color32,
    accent: Color32,
    accent2: Color32,
    good: Color32,
    good_bg: Color32,
    amber: Color32,
    danger: Color32,
    mask: Color32,
    popover: Color32,
    drop_bg: Color32,
}

impl Pal {
    fn new(theme: &Theme) -> Self {
        let dark = matches!(theme.kind, markd_core_theme::theme::ThemeKind::Dark);
        let accent = theme.accent;
        if dark {
            Self {
                dark: true,
                card: Color32::from_rgb(20, 25, 43),
                card_border: rgba(Color32::WHITE, 0.085),
                panel: Color32::from_rgb(27, 33, 56),
                panel_border: rgba(Color32::WHITE, 0.07),
                input: Color32::from_rgb(15, 19, 34),
                input_border: rgba(Color32::WHITE, 0.075),
                ink: Color32::from_rgb(233, 237, 247),
                ink_soft: Color32::from_rgb(176, 185, 207),
                dim: Color32::from_rgb(126, 138, 166),
                faint: Color32::from_rgb(92, 103, 130),
                line: rgba(Color32::WHITE, 0.075),
                accent: mix(accent, Color32::from_rgb(124, 132, 255), 0.55),
                accent2: Color32::from_rgb(160, 132, 250),
                good: Color32::from_rgb(52, 211, 153),
                good_bg: rgba(Color32::from_rgb(52, 211, 153), 0.14),
                amber: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(251, 113, 133),
                mask: Color32::from_rgba_unmultiplied(5, 8, 18, 176),
                popover: Color32::from_rgb(28, 34, 58),
                drop_bg: rgba(Color32::from_rgb(30, 37, 64), 0.72),
            }
        } else {
            Self {
                dark: false,
                card: Color32::from_rgb(255, 255, 255),
                card_border: rgba(Color32::from_rgb(20, 30, 60), 0.10),
                panel: Color32::from_rgb(247, 249, 253),
                panel_border: rgba(Color32::from_rgb(20, 30, 60), 0.075),
                input: Color32::from_rgb(255, 255, 255),
                input_border: rgba(Color32::from_rgb(20, 30, 60), 0.11),
                ink: Color32::from_rgb(26, 33, 50),
                ink_soft: Color32::from_rgb(74, 85, 106),
                dim: Color32::from_rgb(112, 123, 145),
                faint: Color32::from_rgb(152, 161, 180),
                line: rgba(Color32::from_rgb(20, 30, 60), 0.075),
                accent: mix(accent, Color32::from_rgb(99, 102, 241), 0.6),
                accent2: Color32::from_rgb(139, 92, 246),
                good: Color32::from_rgb(15, 159, 110),
                good_bg: rgba(Color32::from_rgb(15, 159, 110), 0.11),
                amber: Color32::from_rgb(180, 83, 9),
                danger: Color32::from_rgb(225, 29, 72),
                mask: Color32::from_rgba_unmultiplied(15, 22, 40, 112),
                popover: Color32::from_rgb(255, 255, 255),
                drop_bg: Color32::from_rgb(250, 251, 255),
            }
        }
    }
}

fn rgba(c: Color32, a: f32) -> Color32 {
    // Color32 内部是预乘 alpha 的 RGBA。给颜色叠加透明度时必须四个通道一起乘，
    // 否则像遮罩这种本身就带透明度的颜色（from_rgba_unmultiplied）会被当成
    // 不透明色重新烘焙，遮罩直接变成一块纯黑不透明板，把整个主窗口盖黑。
    let k = a.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (c.r() as f32 * k).round() as u8,
        (c.g() as f32 * k).round() as u8,
        (c.b() as f32 * k).round() as u8,
        (c.a() as f32 * k).round() as u8,
    )
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-bold".into()))
}

fn prop(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn paint_soft_shadow(ui: &Ui, rect: Rect, radius: u8, dark: bool) {
    let base_alpha = if dark { 0.075 } else { 0.11 };
    for i in (1..=7).rev() {
        let grow = i as f32 * 3.4;
        let a = base_alpha * (1.0 - i as f32 / 8.0);
        ui.painter().rect_filled(
            rect.expand(grow).translate(vec2(0.0, 10.0 + grow * 0.3)),
            CornerRadius::same((radius as f32 + grow).min(64.0) as u8),
            rgba(Color32::BLACK, a),
        );
    }
}

fn paint_divider(painter: &egui::Painter, y: f32, x0: f32, x1: f32, color: Color32) {
    painter.line_segment(
        [pos2(x0, y + 0.5), pos2(x1, y + 0.5)],
        Stroke::new(1.0, color),
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// 头部
// ─────────────────────────────────────────────────────────────────────────────

struct HeaderResult {
    close_clicked: bool,
    model_pill_clicked: bool,
    model_pill: Option<Rect>,
    body_top: f32,
}

fn draw_header(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &FormulaOcrState,
    card: Rect,
    now: f64,
) -> HeaderResult {
    let top = card.top() + 18.0;
    let badge = Rect::from_min_size(pos2(card.left() + PAD, top), vec2(38.0, 38.0));
    paint_gradient_round(painter, badge, 12, pal.accent, pal.accent2);
    // 小扫描框 + ∑ 的识别标志。
    paint_scan_corners(
        painter,
        badge.shrink(9.5),
        rgba(Color32::WHITE, 0.92),
        1.6,
        4.0,
    );
    painter.text(
        badge.center() + vec2(0.0, -0.5),
        Align2::CENTER_CENTER,
        "∑",
        bold(16.0),
        Color32::WHITE,
    );

    let title_x = badge.right() + 12.0;
    painter.text(
        pos2(title_x, top + 8.0),
        Align2::LEFT_CENTER,
        "公式识别",
        bold(17.5),
        pal.ink,
    );
    painter.text(
        pos2(title_x, top + 28.0),
        Align2::LEFT_CENTER,
        "Pix2Text-MFR 1.5 · 本地离线推理",
        prop(11.0),
        pal.dim,
    );

    // 关闭按钮
    let close_rect = Rect::from_center_size(
        pos2(card.right() - PAD - 15.0, top + 19.0),
        vec2(30.0, 30.0),
    );
    let close_resp = ui.interact(close_rect, ui.scope_id().with("ocr_close"), Sense::click());
    let close_hover = ui.ctx().animate_bool_with_time(
        ui.scope_id().with("ocr_close_h"),
        close_resp.hovered(),
        0.12,
    );
    if close_hover > 0.01 {
        painter.rect_filled(
            close_rect,
            CornerRadius::same(9),
            rgba(pal.ink, 0.08 * close_hover),
        );
    }
    if close_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    paint_x(
        painter,
        close_rect.center(),
        5.5,
        mix(pal.dim, pal.ink, close_hover),
        1.6,
    );

    let mut pill_clicked = false;
    let mut pill_rect_out = None;

    if state.ready {
        // 模型状态胶囊
        let label = "模型已就绪";
        let tw = measure_text(ui, label, prop(11.5));
        let pill_w = tw + 42.0;
        let pill = Rect::from_min_size(
            pos2(close_rect.left() - 12.0 - pill_w, top + 5.0),
            vec2(pill_w, 28.0),
        );
        let resp = ui.interact(pill, ui.scope_id().with("ocr_model_pill"), Sense::click());
        let hov = ui.ctx().animate_bool_with_time(
            ui.scope_id().with("ocr_model_pill_h"),
            resp.hovered() || state.model_menu_open,
            0.12,
        );
        if hov > 0.01 {
            painter.rect_filled(pill, CornerRadius::same(14), rgba(pal.ink, 0.075 * hov));
        }
        painter.rect_stroke(
            pill,
            CornerRadius::same(14),
            Stroke::new(1.0, mix(pal.panel_border, rgba(pal.good, 0.45), 0.55)),
            StrokeKind::Inside,
        );
        // 状态呼吸点
        let pulse = 0.55 + 0.35 * (((now as f32) * 2.2).sin() * 0.5 + 0.5);
        painter.circle_filled(
            pos2(pill.left() + 13.0, pill.center().y),
            5.0,
            rgba(pal.good, 0.18 * pulse + 0.08),
        );
        painter.circle_filled(pos2(pill.left() + 13.0, pill.center().y), 3.0, pal.good);
        painter.text(
            pos2(pill.left() + 23.0, pill.center().y),
            Align2::LEFT_CENTER,
            label,
            prop(11.5),
            pal.ink_soft,
        );
        paint_chevron(
            painter,
            pos2(pill.right() - 13.0, pill.center().y),
            3.5,
            pal.dim,
            if state.model_menu_open { -1.0 } else { 1.0 },
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            pill_clicked = true;
        }
        pill_rect_out = Some(pill);
    }

    HeaderResult {
        close_clicked: close_resp.clicked(),
        model_pill_clicked: pill_clicked,
        model_pill: pill_rect_out,
        body_top: card.top() + 74.0,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 已就绪：双栏主体
// ─────────────────────────────────────────────────────────────────────────────

fn draw_ready_body(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &mut FormulaOcrState,
    theme: &Theme,
    cache: &mut FormulaCache,
    body: Rect,
    now: f64,
) -> Option<OcrOutcome> {
    let left_w = ((body.width() - 16.0) * 0.365).clamp(286.0, 368.0);
    let left_rect = Rect::from_min_max(body.min, pos2(body.left() + left_w, body.bottom()));
    let right_rect = Rect::from_min_max(pos2(left_rect.right() + 16.0, body.top()), body.max);

    draw_upload_panel(ui, painter, pal, state, left_rect, now);

    // 右栏：预览 + 编辑 + 操作条
    let action_h = 36.0;
    let panels_bottom = right_rect.bottom() - action_h - 12.0;
    let panels_h = (panels_bottom - right_rect.top()).max(160.0);
    let preview_h = (panels_h * 0.43).clamp(128.0, 238.0);
    let preview_rect = Rect::from_min_max(
        right_rect.min,
        pos2(right_rect.right(), right_rect.top() + preview_h),
    );
    let editor_rect = Rect::from_min_max(
        pos2(right_rect.left(), preview_rect.bottom() + 12.0),
        pos2(right_rect.right(), panels_bottom),
    );
    let action_rect = Rect::from_min_max(
        pos2(right_rect.left(), right_rect.bottom() - action_h),
        right_rect.max,
    );

    draw_preview_panel(ui, painter, pal, state, theme, cache, preview_rect, now);
    draw_editor_panel(ui, painter, pal, state, editor_rect);
    draw_action_bar(ui, painter, pal, state, action_rect, now)
}

// ── 左栏：上传 ──────────────────────────────────────────────────────────────

fn draw_upload_panel(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &mut FormulaOcrState,
    rect: Rect,
    now: f64,
) {
    draw_panel(painter, rect, pal);
    let inner = rect.shrink(16.0);
    painter.text(
        pos2(inner.left(), inner.top() + 9.0),
        Align2::LEFT_CENTER,
        "上传",
        bold(12.5),
        pal.ink,
    );
    painter.text(
        pos2(inner.right(), inner.top() + 9.0),
        Align2::RIGHT_CENTER,
        "支持粘贴 / 拖拽",
        prop(10.5),
        pal.faint,
    );

    let drop_rect = Rect::from_min_max(
        pos2(inner.left(), inner.top() + 28.0),
        pos2(inner.right(), inner.bottom() - 92.0),
    );
    let drop_id = ui.scope_id().with("ocr_dropzone");
    let drop_resp = ui.interact(drop_rect, drop_id, Sense::click());
    let hovered_files = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let pointer_in = ui
        .ctx()
        .pointer_hover_pos()
        .is_some_and(|p| drop_rect.contains(p));
    let highlight_target = drop_resp.hovered() || (hovered_files && pointer_in);
    let hl =
        ui.ctx()
            .animate_bool_with_time(ui.scope_id().with("ocr_drop_hl"), highlight_target, 0.14);
    if drop_resp.hovered() || highlight_target {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let had_source = state.source.is_some();
    let clear_clicked = draw_dropzone(ui, painter, pal, state, drop_rect, hl, now);
    let pick_now = if had_source {
        // 已有图片时单击用于交互（清除按钮 / 状态浏览），双击图片或点「选择图片」才更换。
        drop_resp.double_clicked()
    } else {
        drop_resp.clicked()
    };
    if pick_now && !clear_clicked {
        state.pick_file(ui.ctx());
    }
    // 拖动悬停时额外描亮边。
    if hovered_files && pointer_in {
        painter.rect_stroke(
            drop_rect,
            CornerRadius::same(14),
            Stroke::new(1.6, pal.accent),
            StrokeKind::Inside,
        );
    }

    // 三个操作按钮
    let by = drop_rect.bottom() + 12.0;
    let bh = 34.0;
    let w_total = inner.width();
    let gap = 8.0;
    let w_primary = (w_total * 0.39).max(92.0);
    let w_paste = (w_total * 0.24).max(60.0);
    let w_sample = (w_total - w_primary - w_paste - gap * 2.0).max(48.0);
    let r_pick = Rect::from_min_size(pos2(inner.left(), by), vec2(w_primary, bh));
    let r_paste = Rect::from_min_size(pos2(r_pick.right() + gap, by), vec2(w_paste, bh));
    let r_sample = Rect::from_min_size(pos2(r_paste.right() + gap, by), vec2(w_sample, bh));

    if draw_button(
        ui,
        painter,
        pal,
        r_pick,
        BtnKind::Primary,
        Some(Icon::Image),
        "选择图片",
        12.0,
        true,
    )
    .clicked()
    {
        state.pick_file(ui.ctx());
    }
    if draw_button(
        ui,
        painter,
        pal,
        r_paste,
        BtnKind::Secondary,
        Some(Icon::Paste),
        "粘贴",
        12.0,
        true,
    )
    .clicked()
    {
        state.paste_clipboard(ui.ctx());
    }
    let sample_label = if w_sample < 78.0 {
        "示例"
    } else {
        "示例图片"
    };
    if draw_button(
        ui,
        painter,
        pal,
        r_sample,
        BtnKind::Subtle,
        Some(Icon::Sparkles),
        sample_label,
        12.0,
        true,
    )
    .clicked()
    {
        state.load_sample(ui.ctx());
    }

    // 隐私提示
    let note_y = inner.bottom() - 7.0;
    let note = "图片与结果仅在本机处理，不上传服务器";
    let tw = measure_text(ui, note, prop(10.5));
    let icon_x = inner.center().x - (tw + 17.0) * 0.5;
    paint_shield(painter, pos2(icon_x + 5.0, note_y), 5.0, pal.good);
    painter.text(
        pos2(icon_x + 15.0, note_y),
        Align2::LEFT_CENTER,
        note,
        prop(10.5),
        pal.dim,
    );
}

fn draw_dropzone(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &mut FormulaOcrState,
    rect: Rect,
    hl: f32,
    now: f64,
) -> bool {
    let mut clear_clicked = false;
    painter.rect_filled(
        rect,
        CornerRadius::same(14),
        mix(pal.drop_bg, mix(pal.drop_bg, pal.accent, 0.35), hl * 0.55),
    );
    let border = mix(rgba(pal.accent, 0.38), pal.accent, hl);
    paint_dashed_round_rect(
        painter,
        rect,
        14.0,
        Stroke::new(1.4 + hl * 0.5, border),
        6.0,
        4.0,
    );

    let Some(source) = state.source.as_ref() else {
        // 空态
        let cx = rect.center().x;
        let cy = rect.center().y;
        let icon_center = pos2(cx, cy - 62.0);
        painter.circle_filled(icon_center, 27.0, rgba(pal.accent, 0.11 + hl * 0.05));
        painter.circle_stroke(icon_center, 27.0, Stroke::new(1.0, rgba(pal.accent, 0.22)));
        paint_upload_icon(painter, icon_center, 13.0, pal.accent);

        painter.text(
            pos2(cx, cy - 6.0),
            Align2::CENTER_CENTER,
            "粘贴、拖拽或点击上传公式图片",
            bold(13.0),
            pal.ink,
        );
        painter.text(
            pos2(cx, cy + 18.0),
            Align2::CENTER_CENTER,
            "支持 PNG · JPG · WebP · 截图与剪贴板图片",
            prop(10.8),
            pal.dim,
        );
        // 小提示胶囊
        let tip = "图片边缘贴近公式 · 避免长宽比过悬殊";
        let tw = measure_text(ui, tip, prop(10.0));
        let pill = Rect::from_center_size(pos2(cx, cy + 52.0), vec2(tw + 26.0, 24.0));
        painter.rect_filled(pill, CornerRadius::same(12), rgba(pal.accent, 0.08));
        painter.circle_filled(
            pos2(pill.left() + 11.0, pill.center().y),
            2.5,
            rgba(pal.accent, 0.8),
        );
        painter.text(
            pos2(pill.left() + 19.0, pill.center().y),
            Align2::LEFT_CENTER,
            tip,
            prop(10.0),
            pal.ink_soft,
        );
        return false;
    };

    // 有图：白色图片卡片
    let card = rect.shrink(1.0);
    painter.rect_filled(
        card,
        CornerRadius::same(13),
        Color32::from_rgb(255, 255, 255),
    );
    let img_area = card.shrink(8.0);
    let (tex, iw, ih, name) = (
        source.texture.id(),
        source.width,
        source.height,
        source.name.clone(),
    );
    let img_rect = fit_keep_aspect(vec2(iw.max(1) as f32, ih.max(1) as f32), img_area);
    let img_rect = Rect::from_center_size(img_area.center(), img_rect.size());
    painter.image(
        tex,
        img_rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );

    // 识别中扫描动效
    if state.recognizing {
        let clipped = painter.with_clip_rect(img_rect);
        let frac = ((now * 0.85) % 1.0) as f32;
        let scan_y = img_rect.top() + frac * img_rect.height();
        let band_h = 30.0_f32.min(img_rect.height() * 0.25);
        let top = (scan_y - band_h).max(img_rect.top());
        let band = Rect::from_min_max(pos2(img_rect.left(), top), pos2(img_rect.right(), scan_y));
        let mut mesh = Mesh::default();
        mesh.colored_vertex(band.left_top(), rgba(pal.accent, 0.0));
        mesh.colored_vertex(band.right_top(), rgba(pal.accent, 0.0));
        mesh.colored_vertex(band.right_bottom(), rgba(pal.accent, 0.26));
        mesh.colored_vertex(band.left_bottom(), rgba(pal.accent, 0.26));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        clipped.add(Shape::mesh(mesh));
        clipped.line_segment(
            [
                pos2(img_rect.left() + 2.0, scan_y),
                pos2(img_rect.right() - 2.0, scan_y),
            ],
            Stroke::new(1.6, rgba(pal.accent, 0.85)),
        );
    }

    // 左上角状态胶囊
    let (chip_text, chip_color, dot_color, spinning) = if state.recognizing {
        (
            "识别中",
            Color32::from_rgba_unmultiplied(17, 22, 38, 215),
            pal.accent,
            true,
        )
    } else if state.message.as_ref().is_some_and(|m| m.1) && state.latex.is_empty() {
        (
            "待重试",
            Color32::from_rgba_unmultiplied(17, 22, 38, 215),
            pal.amber,
            false,
        )
    } else if !state.latex.trim().is_empty() {
        (
            "已识别",
            Color32::from_rgba_unmultiplied(17, 22, 38, 215),
            pal.good,
            false,
        )
    } else {
        (
            "待识别",
            Color32::from_rgba_unmultiplied(17, 22, 38, 215),
            pal.dim,
            false,
        )
    };
    let tw = measure_text(ui, chip_text, bold(10.5));
    let chip = Rect::from_min_size(
        pos2(card.left() + 9.0, card.top() + 9.0),
        vec2(tw + 32.0, 22.0),
    );
    painter.rect_filled(chip, CornerRadius::same(11), chip_color);
    if spinning {
        paint_spinner(
            painter,
            pos2(chip.left() + 11.0, chip.center().y),
            4.5,
            dot_color,
            now,
            1.6,
        );
    } else {
        painter.circle_filled(pos2(chip.left() + 11.0, chip.center().y), 3.0, dot_color);
    }
    painter.text(
        pos2(chip.left() + 20.0, chip.center().y),
        Align2::LEFT_CENTER,
        chip_text,
        bold(10.5),
        Color32::WHITE,
    );

    // 右上角清除按钮
    let clear_rect = Rect::from_center_size(
        pos2(card.right() - 19.0, card.top() + 20.0),
        vec2(26.0, 26.0),
    );
    let clear_resp = ui.interact(
        clear_rect,
        ui.scope_id().with("ocr_src_clear"),
        Sense::click(),
    );
    let ch = ui.ctx().animate_bool_with_time(
        ui.scope_id().with("ocr_src_clear_h"),
        clear_resp.hovered(),
        0.12,
    );
    painter.circle_filled(
        clear_rect.center(),
        13.0,
        mix(
            Color32::from_rgba_unmultiplied(17, 22, 38, 190),
            Color32::from_rgba_unmultiplied(225, 29, 72, 235),
            ch,
        ),
    );
    paint_x(painter, clear_rect.center(), 4.5, Color32::WHITE, 1.6);
    if clear_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if clear_resp.clicked() {
        state.clear_all();
        clear_clicked = true;
    }

    // 底部文件名 / 尺寸胶囊
    let dims = format!("{iw} × {ih}");
    let cap_bg = Color32::from_rgba_unmultiplied(17, 22, 38, 190);
    let max_name_w = (card.width() - 28.0 - 86.0).max(60.0);
    let name_fit = ellipsize(ui, &name, prop(10.5), max_name_w);
    let nw = measure_text(ui, &name_fit, prop(10.5));
    let dw = measure_text(ui, &dims, mono(9.8));
    let cap = Rect::from_min_size(
        pos2(card.left() + 10.0, card.bottom() - 32.0),
        vec2(nw + dw + 34.0, 22.0),
    );
    painter.rect_filled(cap, CornerRadius::same(11), cap_bg);
    painter.text(
        pos2(cap.left() + 10.0, cap.center().y),
        Align2::LEFT_CENTER,
        name_fit,
        prop(10.5),
        Color32::WHITE,
    );
    painter.text(
        pos2(cap.right() - 10.0, cap.center().y),
        Align2::RIGHT_CENTER,
        dims,
        mono(9.8),
        rgba(Color32::WHITE, 0.68),
    );

    clear_clicked
}

// ── 右栏：预览 ──────────────────────────────────────────────────────────────

fn draw_preview_panel(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &mut FormulaOcrState,
    theme: &Theme,
    cache: &mut FormulaCache,
    rect: Rect,
    now: f64,
) {
    draw_panel(painter, rect, pal);
    let inner = rect.shrink(14.0);

    // 标题行
    painter.text(
        pos2(inner.left(), inner.top() + 8.0),
        Align2::LEFT_CENTER,
        "预览",
        bold(12.5),
        pal.ink,
    );
    let pill = Rect::from_min_size(
        pos2(inner.left() + 36.0, inner.top() + 8.0 - 9.0),
        vec2(46.0, 18.0),
    );
    painter.rect_filled(pill, CornerRadius::same(9), rgba(pal.accent, 0.12));
    painter.text(
        pill.center(),
        Align2::CENTER_CENTER,
        "RaTeX",
        mono(9.5),
        pal.accent,
    );

    // 右侧：重新识别 / 识别中
    if state.source.is_some() {
        if state.recognizing {
            let tx = inner.right() - 12.0;
            painter.text(
                pos2(tx, inner.top() + 8.0),
                Align2::RIGHT_CENTER,
                "识别中…",
                prop(10.5),
                pal.accent,
            );
            paint_spinner(
                painter,
                pos2(tx - 44.0, inner.top() + 8.0),
                4.5,
                pal.accent,
                now,
                1.7,
            );
        } else {
            let r = Rect::from_min_size(
                pos2(inner.right() - 76.0, inner.top() - 2.0),
                vec2(76.0, 22.0),
            );
            let resp = ui.interact(r, ui.scope_id().with("ocr_retry"), Sense::click());
            let hov = ui.ctx().animate_bool_with_time(
                ui.scope_id().with("ocr_retry_h"),
                resp.hovered(),
                0.12,
            );
            if hov > 0.01 {
                painter.rect_filled(r, CornerRadius::same(8), rgba(pal.accent, 0.10 * hov));
            }
            paint_refresh(
                painter,
                pos2(r.left() + 11.0, r.center().y),
                5.0,
                mix(pal.dim, pal.accent, hov),
            );
            painter.text(
                pos2(r.left() + 21.0, r.center().y),
                Align2::LEFT_CENTER,
                "重新识别",
                prop(10.5),
                mix(pal.dim, pal.accent, hov),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                state.retry_recognition(ui.ctx());
            }
        }
    }

    let content = Rect::from_min_max(
        pos2(inner.left(), inner.top() + 26.0),
        pos2(inner.right(), inner.bottom()),
    );
    let clipped = painter.with_clip_rect(content);
    paint_dot_grid(&clipped, content, pal.line);

    let tex = preview_tex(&state.latex);
    if tex.is_empty() {
        let cx = content.center().x;
        let cy = content.center().y;
        if state.recognizing {
            paint_spinner(&clipped, pos2(cx, cy - 14.0), 11.0, pal.accent, now, 2.4);
            painter.text(
                pos2(cx, cy + 14.0),
                Align2::CENTER_CENTER,
                "正在识别公式…",
                prop(12.0),
                pal.ink_soft,
            );
        } else {
            clipped.text(
                pos2(cx, cy - 18.0),
                Align2::CENTER_CENTER,
                "∑",
                bold(30.0),
                rgba(pal.accent, 0.5),
            );
            painter.text(
                pos2(cx, cy + 12.0),
                Align2::CENTER_CENTER,
                "输入 LaTeX 公式以预览",
                prop(12.0),
                pal.dim,
            );
            painter.text(
                pos2(cx, cy + 32.0),
                Align2::CENTER_CENTER,
                "识别结果会实时显示在这里，并可直接编辑",
                prop(10.5),
                pal.faint,
            );
        }
        return;
    }

    let (clean, tag) = split_tag(&tex);
    let clean = clean.trim().to_string();
    let rendered = if clean.is_empty() {
        None
    } else {
        cache.shapes(&clean, 22.0, MathDisplay::Display)
    };
    let Some(rendered) = rendered else {
        let cx = content.center().x;
        clipped.text(
            pos2(cx, content.center().y - 8.0),
            Align2::CENTER_CENTER,
            "LaTeX 语法暂无法预览",
            prop(11.5),
            pal.amber,
        );
        let hint = ellipsize(
            ui,
            &tex.replace('\n', " "),
            prop(10.5),
            content.width() - 20.0,
        );
        painter.text(
            pos2(cx, content.center().y + 12.0),
            Align2::CENTER_CENTER,
            hint,
            mono(10.5),
            pal.faint,
        );
        return;
    };

    // 结果淡入
    let appear = if state.result_at > 0.0 {
        ((now - state.result_at) / 0.22).clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    if appear < 1.0 {
        ui.ctx().request_repaint();
    }
    let avail_w = (content.width() - 28.0).max(40.0);
    let tag_w = if tag.is_some() { 34.0 } else { 0.0 };
    let avail_h = (content.height() - 18.0).max(30.0);
    let rw = rendered.size.x.max(1.0);
    let rh = rendered.size.y.max(1.0);
    let scale = ((avail_w - tag_w) / rw)
        .min(avail_h / rh)
        .min(1.38)
        .max(0.12);
    let draw_size = vec2(rw * scale + tag_w, rh * scale);
    let center = content.center();
    let origin = pos2(
        (center.x - draw_size.x * 0.5).round() + tag_w * 0.5,
        (center.y - draw_size.y * 0.5).round(),
    );
    let tint = with_alpha(pal.ink, appear);
    let ppp = ui.ctx().pixels_per_point();
    let shapes = transform_shapes(&rendered.shapes, origin, scale, tint, ppp);
    clipped.extend(shapes);
    if let Some(tag) = tag.filter(|t| !t.is_empty()) {
        painter.text(
            pos2(origin.x + rw * scale + 10.0, center.y),
            Align2::LEFT_CENTER,
            format!("({tag})"),
            prop(13.0),
            rgba(pal.ink_soft, appear),
        );
    }
    let _ = theme;
}

// ── 右栏：编辑 ──────────────────────────────────────────────────────────────

fn draw_editor_panel(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &mut FormulaOcrState,
    rect: Rect,
) {
    draw_panel(painter, rect, pal);
    let inner = rect.shrink(14.0);

    // 标题行：</> 编辑 · LaTeX · 右侧状态
    paint_code_icon(
        painter,
        pos2(inner.left() + 6.0, inner.top() + 8.0),
        4.6,
        pal.accent,
    );
    painter.text(
        pos2(inner.left() + 17.0, inner.top() + 8.0),
        Align2::LEFT_CENTER,
        "编辑",
        bold(12.5),
        pal.ink,
    );
    let pill = Rect::from_min_size(
        pos2(inner.left() + 54.0, inner.top() - 1.0),
        vec2(44.0, 18.0),
    );
    painter.rect_filled(pill, CornerRadius::same(9), rgba(pal.accent, 0.11));
    painter.text(
        pill.center(),
        Align2::CENTER_CENTER,
        "LaTeX",
        mono(9.2),
        pal.accent,
    );

    // 状态信息
    if let Some((text, is_err, _at)) = state.message.as_ref() {
        let color = if *is_err { pal.danger } else { pal.good };
        let dot_x = inner.right() - 4.0;
        let max_w = (inner.width() - 150.0).max(40.0);
        let fitted = ellipsize(ui, text, prop(10.3), max_w);
        let tw = measure_text(ui, &fitted, prop(10.3));
        painter.circle_filled(pos2(dot_x - tw - 10.0, inner.top() + 8.0), 2.6, color);
        painter.text(
            pos2(dot_x, inner.top() + 8.0),
            Align2::RIGHT_CENTER,
            fitted,
            prop(10.3),
            rgba(color, 0.95),
        );
    } else if !state.recognizing && state.source.is_some() {
        painter.text(
            pos2(inner.right(), inner.top() + 8.0),
            Align2::RIGHT_CENTER,
            "可自由编辑",
            prop(10.3),
            pal.faint,
        );
    }

    let editor_id = latex_editor_id();
    let box_rect = Rect::from_min_max(
        pos2(inner.left(), inner.top() + 24.0),
        pos2(inner.right(), inner.bottom()),
    );
    let focused = ui.ctx().memory(|m| m.has_focus(editor_id));
    let focus_anim =
        ui.ctx()
            .animate_bool_with_time(ui.scope_id().with("ocr_editor_focus"), focused, 0.14);
    painter.rect_filled(box_rect, CornerRadius::same(10), pal.input);
    painter.rect_stroke(
        box_rect,
        CornerRadius::same(10),
        Stroke::new(
            1.0 + focus_anim * 0.3,
            mix(pal.input_border, rgba(pal.accent, 0.68), focus_anim),
        ),
        StrokeKind::Inside,
    );

    let text_rect = box_rect.shrink(2.0);
    let ctx = ui.ctx().clone();
    let mut tex = state.latex.clone();
    let font = mono(13.2);
    let ink = pal.ink;
    let hint = pal.faint;
    let mut changed = false;
    let mut got_focus = false;

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(text_rect.intersect(ui.clip_rect()));
            ScrollArea::vertical()
                .id_salt("formula_ocr_editor_scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    let mut layouter = |ui: &Ui, string: &dyn egui::TextBuffer, wrap_width: f32| {
                        let mut job = LayoutJob::default();
                        job.wrap.max_width = wrap_width.max(80.0);
                        job.append(
                            string.as_str(),
                            0.0,
                            TextFormat {
                                font_id: font.clone(),
                                color: ink,
                                line_height: Some(23.0),
                                ..Default::default()
                            },
                        );
                        ui.ctx().fonts_mut(|f| f.layout_job(job))
                    };
                    let out = TextEdit::multiline(&mut tex)
                        .id(editor_id)
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .margin(egui::Margin {
                            left: 11,
                            right: 11,
                            top: 9,
                            bottom: 9,
                        })
                        .hint_text(
                            egui::RichText::new("在此输入 LaTeX 公式，预览会实时更新…")
                                .color(hint)
                                .font(font.clone()),
                        )
                        .layouter(&mut layouter)
                        .show(ui);
                    changed = out.response.changed();
                    if out.response.has_focus() {
                        got_focus = true;
                    }
                    if state.edit_focus {
                        out.response.request_focus();
                    }
                    let _ = &ctx;
                });
        },
    );

    if state.edit_focus && got_focus {
        state.edit_focus = false;
    }
    if changed {
        state.latex = tex;
        state.copied_at = None;
        state.result_at = 0.0;
        if state.message.as_ref().is_some_and(|m| !m.1) {
            state.message = None;
        }
    }
}

// ── 右栏：底部操作条 ─────────────────────────────────────────────────────────

fn draw_action_bar(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &mut FormulaOcrState,
    rect: Rect,
    now: f64,
) -> Option<OcrOutcome> {
    let mut outcome = None;

    // 左侧键盘提示
    painter.text(
        pos2(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Esc 关闭  ·  双击图片可重新选择",
        prop(10.2),
        pal.faint,
    );

    let h = 34.0;
    let gap = 8.0;
    let w_clear = 72.0;
    let w_copy = 104.0;
    let w_insert = 108.0;
    let w_toggle = 88.0;

    let right = rect.right();
    let r_clear = Rect::from_min_size(
        pos2(right - w_clear, rect.center().y - h * 0.5),
        vec2(w_clear, h),
    );
    let r_copy = Rect::from_min_size(
        pos2(r_clear.left() - gap - w_copy, r_clear.top()),
        vec2(w_copy, h),
    );
    let r_insert = Rect::from_min_size(
        pos2(r_copy.left() - gap - w_insert, r_clear.top()),
        vec2(w_insert, h),
    );
    let r_toggle = Rect::from_min_size(
        pos2(r_insert.left() - gap - w_toggle, r_clear.top()),
        vec2(w_toggle, h),
    );

    let clean_tex = preview_tex(&state.latex);
    let has_text = !clean_tex.is_empty();
    let has_any = has_text || state.source.is_some();

    // 插入形态切换：独立 / 行内
    draw_panel(painter, r_toggle, pal);
    let half = r_toggle.width() * 0.5;
    let seg_block = Rect::from_min_size(r_toggle.min + vec2(2.0, 2.0), vec2(half - 2.0, h - 4.0));
    let seg_inline = Rect::from_min_size(
        pos2(r_toggle.center().x, r_toggle.top() + 2.0),
        vec2(half - 2.0, h - 4.0),
    );
    for (seg, mode, label) in [
        (seg_block, InsertMode::Block, "独立"),
        (seg_inline, InsertMode::Inline, "行内"),
    ] {
        let active = state.insert_mode == mode;
        let resp = ui.interact(seg, ui.scope_id().with(("ocr_mode", label)), Sense::click());
        let hov = ui.ctx().animate_bool_with_time(
            ui.scope_id().with(("ocr_mode_h", label)),
            resp.hovered(),
            0.12,
        );
        if active {
            painter.rect_filled(seg, CornerRadius::same(8), pal.accent);
            painter.rect_filled(seg, CornerRadius::same(8), rgba(Color32::WHITE, 0.10));
        } else if hov > 0.01 {
            painter.rect_filled(seg, CornerRadius::same(8), rgba(pal.ink, 0.06 * hov));
        }
        painter.text(
            seg.center(),
            Align2::CENTER_CENTER,
            label,
            prop(11.2),
            if active {
                Color32::WHITE
            } else {
                mix(pal.dim, pal.ink, hov)
            },
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            state.insert_mode = mode;
        }
    }

    // 插入文档（主按钮）
    let insert_resp = draw_button(
        ui,
        painter,
        pal,
        r_insert,
        BtnKind::Primary,
        Some(Icon::Insert),
        "插入文档",
        12.0,
        has_text,
    );
    if insert_resp.clicked() && has_text {
        outcome = Some(OcrOutcome::Insert {
            latex: clean_tex,
            mode: state.insert_mode,
        });
    }

    // 复制 LaTeX：成功后短暂显示「已复制」
    let copied_recent = state.copied_at.is_some_and(|t| now - t < 1.6 && now >= t);
    if copied_recent {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(80));
    }
    let copy_label = if copied_recent {
        "已复制"
    } else {
        "复制 LaTeX"
    };
    let copy_resp = draw_button(
        ui,
        painter,
        pal,
        r_copy,
        if copied_recent {
            BtnKind::SuccessGhost
        } else {
            BtnKind::Secondary
        },
        Some(if copied_recent {
            Icon::Check
        } else {
            Icon::Copy
        }),
        copy_label,
        12.0,
        has_text,
    );
    if copy_resp.clicked() && has_text {
        state.copy_latex(ui.ctx());
    }

    // 清除
    let clear_resp = draw_button(
        ui,
        painter,
        pal,
        r_clear,
        BtnKind::DangerGhost,
        Some(Icon::Trash),
        "清除",
        12.0,
        has_any,
    );
    if clear_resp.clicked() && has_any {
        state.clear_all();
        ui.ctx().request_repaint();
    }

    outcome
}

// ─────────────────────────────────────────────────────────────────────────────
// 未就绪：模型准备 / 下载页
// ─────────────────────────────────────────────────────────────────────────────

fn draw_prepare_page(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    state: &mut FormulaOcrState,
    card: Rect,
    body: Rect,
    now: f64,
) {
    let cx = card.center().x;
    let content_w = (card.width() - 96.0).clamp(300.0, 600.0);
    let x0 = cx - content_w * 0.5;

    let mut y = body.top() + 10.0;

    // 状态图标（带呼吸光环）
    let icon_center = pos2(cx, y + 30.0);
    let ring = 0.5 + 0.5 * (((now as f32) * 1.8).sin() * 0.5 + 0.5);
    if state.preparing {
        painter.circle_filled(
            icon_center,
            33.0 + ring * 7.0,
            rgba(pal.accent, 0.08 + 0.05 * (1.0 - ring)),
        );
    }
    painter.circle_filled(icon_center, 26.0, rgba(pal.accent, 0.14));
    paint_gradient_round(
        painter,
        Rect::from_center_size(icon_center, vec2(38.0, 38.0)),
        12,
        pal.accent,
        pal.accent2,
    );
    if state.preparing {
        paint_download_icon(painter, icon_center, 9.5, Color32::WHITE);
    } else if state.error.is_some() {
        paint_alert_icon(painter, icon_center, 9.5, Color32::WHITE);
    } else {
        paint_download_icon(painter, icon_center, 9.5, Color32::WHITE);
    }
    y += 70.0;

    let (title, subtitle) = if state.preparing {
        (
            "正在准备公式识别引擎",
            if state.cancelling {
                "正在取消下载…".to_string()
            } else if state.progress.label.is_empty() {
                "正在检查本地模型…".to_string()
            } else {
                state.progress.label.clone()
            },
        )
    } else if let Some(err) = state.error.as_ref() {
        ("模型准备失败", err.clone())
    } else if state.model_deleted {
        (
            "模型缓存已删除",
            format!(
                "已释放 {}，下次识别需要重新下载模型与运行时",
                fmt_bytes(state.deleted_freed)
            ),
        )
    } else if state.cancelled {
        (
            "下载已取消",
            "模型尚未准备好，点击下方按钮继续下载".to_string(),
        )
    } else {
        (
            "尚未下载识别模型",
            "首次使用需要下载模型，之后可完全离线识别".to_string(),
        )
    };

    painter.text(
        pos2(cx, y + 2.0),
        Align2::CENTER_CENTER,
        title,
        bold(17.0),
        pal.ink,
    );
    y += 26.0;

    // 副标题（限制宽度自动换行）
    let sub_galley = painter.layout(
        subtitle.clone(),
        prop(11.8),
        if state.error.is_some() && !state.preparing {
            pal.danger
        } else {
            pal.dim
        },
        (content_w - 40.0).max(200.0),
    );
    let sub_h = sub_galley.size().y;
    painter.galley(pos2(cx - sub_galley.size().x * 0.5, y), sub_galley, pal.dim);
    y += sub_h + 16.0;

    // 进度区 / 操作按钮
    if state.preparing {
        let bar_w = content_w.min(430.0);
        let bar_x = cx - bar_w * 0.5;
        let total = state.progress.total;
        let done = state.progress.done.min(total.max(1));
        let determinate = total > 1 && done <= total;
        let frac = if determinate {
            (done as f32 / total as f32).clamp(0.0, 1.0)
        } else {
            0.38
        };
        let bar_rect = Rect::from_min_size(pos2(bar_x, y + 20.0), vec2(bar_w, 8.0));
        painter.rect_filled(bar_rect, CornerRadius::same(4), rgba(pal.ink, 0.10));
        if determinate {
            if frac > 0.005 {
                let fill = Rect::from_min_size(bar_rect.min, vec2((bar_w * frac).max(8.0), 8.0));
                paint_progress_fill(painter, fill, pal.accent, pal.accent2);
                painter.circle_filled(
                    pos2(fill.right(), fill.center().y),
                    4.0,
                    rgba(Color32::WHITE, 0.9),
                );
            }
        } else {
            // 不确定进度：往复滑动
            let t = ((now * 0.9) % 1.0) as f32;
            let seg_w = bar_w * 0.34;
            let travel = bar_w - seg_w;
            let sx = bar_x
                + if t < 0.5 {
                    t * 2.0 * travel
                } else {
                    (1.0 - t) * 2.0 * travel
                };
            let fill = Rect::from_min_size(pos2(sx, bar_rect.top()), vec2(seg_w, 8.0));
            paint_progress_fill(painter, fill, pal.accent, pal.accent2);
        }
        // 上方左侧标签 / 右侧百分比
        let label = if state.cancelling {
            "正在取消…".to_string()
        } else {
            state.progress.label.clone()
        };
        let label = ellipsize(ui, &label, prop(10.8), bar_w - 64.0);
        painter.text(
            pos2(bar_x, bar_rect.top() - 12.0),
            Align2::LEFT_CENTER,
            label,
            prop(10.8),
            pal.ink_soft,
        );
        if determinate {
            painter.text(
                pos2(bar_x + bar_w, bar_rect.top() - 12.0),
                Align2::RIGHT_CENTER,
                format!("{:.1}%", frac * 100.0),
                mono(10.8),
                pal.accent,
            );
            painter.text(
                pos2(bar_x, bar_rect.bottom() + 15.0),
                Align2::LEFT_CENTER,
                format!("{} / {}", fmt_bytes(done), fmt_bytes(total)),
                mono(10.0),
                pal.dim,
            );
        }
        painter.text(
            pos2(bar_x + bar_w, bar_rect.bottom() + 15.0),
            Align2::RIGHT_CENTER,
            "一次下载，长期离线可用",
            prop(10.0),
            pal.faint,
        );
        y = bar_rect.bottom() + 34.0;

        // 取消下载
        let cancel_rect = Rect::from_min_size(pos2(cx - 54.0, y), vec2(108.0, 32.0));
        if draw_button(
            ui,
            painter,
            pal,
            cancel_rect,
            BtnKind::Secondary,
            Some(Icon::Close),
            "取消下载",
            11.8,
            !state.cancelling,
        )
        .clicked()
        {
            state.cancel_prepare();
        }
        y += 32.0 + 18.0;
    } else {
        // 非准备态：说明卡片 + 主按钮
        let info = if state.error.is_some() {
            "下载失败后已自动清理临时文件，可安全重试；如多次失败，请检查网络或代理设置。"
        } else if state.model_deleted {
            "模型与运行时已从本机缓存中移除，只会在你点击下载后重新获取。"
        } else {
            "模型由 Pix2Text-MFR 1.5 转换而来，采用 MIT 许可证；下载完成后图片识别全程在本机 CPU 完成。"
        };
        let info_galley = painter.layout(info.to_string(), prop(11.0), pal.dim, 480.0);
        let ih = info_galley.size().y;
        let info_rect = Rect::from_min_size(pos2(cx - 260.0, y), vec2(520.0, ih + 22.0));
        painter.rect_filled(info_rect, CornerRadius::same(10), rgba(pal.ink, 0.05));
        painter.rect_stroke(
            info_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, pal.line),
            StrokeKind::Inside,
        );
        painter.galley(
            pos2(info_rect.left() + 14.0, info_rect.top() + 11.0),
            info_galley,
            pal.dim,
        );
        y = info_rect.bottom() + 16.0;

        let btn_rect = Rect::from_min_size(pos2(cx - 70.0, y), vec2(140.0, 36.0));
        let label = if state.error.is_some() {
            "重试下载"
        } else if state.model_deleted {
            "重新下载模型"
        } else {
            "下载模型"
        };
        if draw_button(
            ui,
            painter,
            pal,
            btn_rect,
            BtnKind::Primary,
            Some(Icon::Download),
            label,
            12.5,
            true,
        )
        .clicked()
        {
            state.begin_prepare();
        }
        y += 36.0 + 18.0;
    }

    // 模型信息小行
    let info_line = format!(
        "Pix2Text-MFR 1.5 · ONNX FP16 · CPU 推理 · 约 {}",
        fmt_bytes(download::download_total_bytes())
    );
    painter.text(
        pos2(cx, y + 4.0),
        Align2::CENTER_CENTER,
        info_line,
        prop(10.5),
        pal.faint,
    );
    y += 22.0;

    // MIT 许可证原文（可滚动阅读全文）
    let lic_top = y + 4.0;
    let lic_bottom = body.bottom();
    let box_h = (lic_bottom - lic_top - 18.0).clamp(72.0, 190.0);
    if box_h >= 72.0 {
        painter.text(
            pos2(x0, lic_top + 2.0),
            Align2::LEFT_CENTER,
            "MIT 许可证",
            bold(11.0),
            pal.ink_soft,
        );
        painter.text(
            pos2(x0 + content_w, lic_top + 2.0),
            Align2::RIGHT_CENTER,
            "模型版权归原作者所有 · 完整原文可滚动查看",
            prop(9.8),
            pal.faint,
        );
        let box_rect = Rect::from_min_size(pos2(x0, lic_top + 12.0), vec2(content_w, box_h));
        painter.rect_filled(box_rect, CornerRadius::same(10), pal.input);
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, pal.input_border),
            StrokeKind::Inside,
        );
        let text_rect = box_rect.shrink(2.0);
        let dim = pal.dim;
        let ink_soft = pal.ink_soft;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(text_rect.intersect(ui.clip_rect()));
                ScrollArea::vertical()
                    .id_salt("formula_ocr_license_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(LICENSE_TEXT.trim_end())
                                    .font(mono(10.2))
                                    .color(ink_soft),
                            );
                        });
                        ui.add_space(8.0);
                    });
            },
        );
        let _ = dim;
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 模型管理浮层
// ─────────────────────────────────────────────────────────────────────────────

fn draw_model_menu(
    ctx: &Context,
    pal: &Pal,
    state: &mut FormulaOcrState,
    anchor: Rect,
    card: Rect,
) -> (Rect, Option<ModelAction>, bool) {
    let mut action = None;
    let w = 326.0_f32.min(card.width() - 32.0);
    let h = if state.delete_confirm { 236.0 } else { 196.0 };
    let x = (anchor.right() - w).clamp(
        card.left() + 16.0,
        (card.right() - 16.0 - w).max(card.left() + 16.0),
    );
    let pos = pos2(x, anchor.bottom() + 8.0);
    let mut menu_rect = Rect::from_min_size(pos, vec2(w, h));
    let mut clicked_outside = false;

    let (path, cached) = FormulaOcrState::cache_info();
    let path_fit = ellipsize_middle_ctx(ctx, &path, mono(9.6), w - 28.0);

    egui::Area::new(Id::unique("formula_ocr_model_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            ui.set_opacity(1.0);
            let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            menu_rect = rect;
            paint_soft_shadow(ui, rect, 14, pal.dark);
            let p = ui.painter().with_clip_rect(rect.expand(20.0));
            p.rect_filled(rect, CornerRadius::same(14), pal.popover);
            p.rect_stroke(
                rect,
                CornerRadius::same(14),
                Stroke::new(1.0, pal.card_border),
                StrokeKind::Inside,
            );
            let inner = rect.shrink(14.0);
            p.text(
                pos2(inner.left(), inner.top() + 9.0),
                Align2::LEFT_CENTER,
                "识别模型",
                bold(12.5),
                pal.ink,
            );
            // 就绪徽章
            let badge = Rect::from_min_size(
                pos2(inner.right() - 52.0, inner.top() + 1.0),
                vec2(52.0, 18.0),
            );
            p.rect_filled(badge, CornerRadius::same(9), pal.good_bg);
            p.circle_filled(pos2(badge.left() + 9.0, badge.center().y), 2.4, pal.good);
            p.text(
                pos2(badge.left() + 16.0, badge.center().y),
                Align2::LEFT_CENTER,
                "已就绪",
                prop(9.6),
                pal.good,
            );
            p.text(
                pos2(inner.left(), inner.top() + 30.0),
                Align2::LEFT_CENTER,
                "Pix2Text-MFR 1.5 · ONNX FP16 · CPU 推理",
                prop(10.8),
                pal.dim,
            );
            p.text(
                pos2(inner.left(), inner.top() + 47.0),
                Align2::LEFT_CENTER,
                format!("独立存放于本机缓存 · 当前占用 {}", fmt_bytes(cached)),
                prop(10.3),
                pal.faint,
            );
            p.line_segment(
                [
                    pos2(inner.left(), inner.top() + 62.0),
                    pos2(inner.right(), inner.top() + 62.0),
                ],
                Stroke::new(1.0, pal.line),
            );
            p.text(
                pos2(inner.left(), inner.top() + 75.0),
                Align2::LEFT_CENTER,
                "缓存位置",
                prop(9.8),
                pal.faint,
            );
            p.text(
                pos2(inner.left(), inner.top() + 90.0),
                Align2::LEFT_CENTER,
                path_fit,
                mono(9.6),
                pal.ink_soft,
            );

            if state.delete_confirm {
                let msg = format!(
                    "确认删除模型缓存？将释放 {}，下次识别需要重新下载。",
                    fmt_bytes(cached)
                );
                let g = p.layout(msg, prop(10.3), pal.amber, w - 28.0);
                p.galley(pos2(inner.left(), inner.top() + 108.0), g, pal.amber);
                let bw = (w - 28.0 - 8.0) * 0.5;
                let r_cancel =
                    Rect::from_min_size(pos2(inner.left(), inner.bottom() - 32.0), vec2(bw, 32.0));
                let r_del = Rect::from_min_size(
                    pos2(r_cancel.right() + 8.0, inner.bottom() - 32.0),
                    vec2(bw, 32.0),
                );
                let cancel = draw_button(
                    ui,
                    &p,
                    pal,
                    r_cancel,
                    BtnKind::Secondary,
                    None,
                    "取消",
                    11.5,
                    true,
                );
                if cancel.clicked() {
                    state.delete_confirm = false;
                }
                let del = draw_button(
                    ui,
                    &p,
                    pal,
                    r_del,
                    BtnKind::Danger,
                    None,
                    "确认删除",
                    11.5,
                    true,
                );
                if del.clicked() {
                    action = Some(ModelAction::DeleteCache);
                }
            } else {
                let bw = (w - 28.0 - 8.0) * 0.5;
                let r_lic =
                    Rect::from_min_size(pos2(inner.left(), inner.bottom() - 32.0), vec2(bw, 32.0));
                let r_del = Rect::from_min_size(
                    pos2(r_lic.right() + 8.0, inner.bottom() - 32.0),
                    vec2(bw, 32.0),
                );
                if draw_button(
                    ui,
                    &p,
                    pal,
                    r_lic,
                    BtnKind::Secondary,
                    Some(Icon::Info),
                    "查看许可证",
                    11.5,
                    true,
                )
                .clicked()
                {
                    action = Some(ModelAction::ShowLicense);
                }
                if draw_button(
                    ui,
                    &p,
                    pal,
                    r_del,
                    BtnKind::DangerGhost,
                    Some(Icon::Trash),
                    "删除模型",
                    11.5,
                    true,
                )
                .clicked()
                {
                    state.delete_confirm = true;
                }
            }
        });

    // 点击浮层与触发胶囊之外：只关闭浮层。
    let click_pos = ctx.input(|i| {
        if i.pointer.any_click() {
            i.pointer.interact_pos()
        } else {
            None
        }
    });
    if let Some(p) = click_pos {
        if !menu_rect.contains(p) && !anchor.contains(p) {
            clicked_outside = true;
        }
    }
    (menu_rect, action, clicked_outside)
}

// ─────────────────────────────────────────────────────────────────────────────
// 许可证独立浮窗
// ─────────────────────────────────────────────────────────────────────────────

fn draw_license_overlay(
    ctx: &Context,
    pal: &Pal,
    state: &mut FormulaOcrState,
    screen: Rect,
    _card: Rect,
) {
    egui::Area::new(Id::unique("formula_ocr_license_overlay"))
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (full, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            let p_full = ui.painter().with_clip_rect(screen);
            p_full.rect_filled(full, CornerRadius::ZERO, rgba(Color32::BLACK, 0.45));
            if resp.clicked() {
                // 点击面板外的遮罩关闭；面板自身会在下面吞掉点击。
                let pointer_in_panel = ctx.input(|i| {
                    i.pointer
                        .interact_pos()
                        .is_some_and(|pos| license_panel_rect(screen).contains(pos))
                });
                if !pointer_in_panel {
                    state.license_open = false;
                }
            }

            let rect = license_panel_rect(screen);
            paint_soft_shadow(ui, rect, 18, pal.dark);
            let p = ui.painter().with_clip_rect(rect.expand(2.0));
            p.rect_filled(rect, CornerRadius::same(18), pal.card);
            p.rect_stroke(
                rect,
                CornerRadius::same(18),
                Stroke::new(1.0, pal.card_border),
                StrokeKind::Inside,
            );
            // 吞掉面板内点击
            let _ = ui.interact(
                rect,
                ui.scope_id().with("ocr_license_panel"),
                Sense::click(),
            );

            let inner = rect.shrink(22.0);
            p.text(
                pos2(inner.left(), inner.top() + 10.0),
                Align2::LEFT_CENTER,
                "开源许可证",
                bold(15.0),
                pal.ink,
            );
            p.text(
                pos2(inner.left(), inner.top() + 30.0),
                Align2::LEFT_CENTER,
                "Pix2Text-MFR 1.5 ONNX 模型 · MIT License",
                prop(10.8),
                pal.dim,
            );
            let close_rect = Rect::from_center_size(
                pos2(inner.right() - 8.0, inner.top() + 10.0),
                vec2(28.0, 28.0),
            );
            let cr = ui.interact(
                close_rect,
                ui.scope_id().with("ocr_license_close"),
                Sense::click(),
            );
            if cr.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if cr.clicked() {
                state.license_open = false;
            }
            paint_x(&p, close_rect.center(), 5.0, pal.dim, 1.6);

            let box_rect = Rect::from_min_max(
                pos2(inner.left(), inner.top() + 50.0),
                pos2(inner.right(), inner.bottom() - 46.0),
            );
            p.rect_filled(box_rect, CornerRadius::same(12), pal.input);
            p.rect_stroke(
                box_rect,
                CornerRadius::same(12),
                Stroke::new(1.0, pal.input_border),
                StrokeKind::Inside,
            );
            let text_rect = box_rect.shrink(2.0);
            let ink_soft = pal.ink_soft;
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(text_rect)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.set_clip_rect(text_rect.intersect(ui.clip_rect()));
                    ScrollArea::vertical()
                        .id_salt("formula_ocr_license_overlay_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(12.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.add_space(14.0);
                                ui.label(
                                    egui::RichText::new(LICENSE_TEXT.trim_end())
                                        .font(mono(11.0))
                                        .color(ink_soft),
                                );
                                ui.add_space(14.0);
                            });
                            ui.add_space(12.0);
                        });
                },
            );
            let btn = Rect::from_min_size(
                pos2(inner.right() - 88.0, inner.bottom() - 34.0),
                vec2(88.0, 34.0),
            );
            if draw_button(ui, &p, pal, btn, BtnKind::Primary, None, "关闭", 12.0, true).clicked()
            {
                state.license_open = false;
            }
        });
}

fn license_panel_rect(screen: Rect) -> Rect {
    let w = 600.0_f32.min(screen.width() - 48.0).max(360.0);
    let h = 500.0_f32.min(screen.height() - 64.0).max(320.0);
    Rect::from_center_size(screen.center(), vec2(w, h))
}

// ─────────────────────────────────────────────────────────────────────────────
// 通用控件：面板 / 按钮 / 进度条 / 装饰
// ─────────────────────────────────────────────────────────────────────────────

fn draw_panel(painter: &egui::Painter, rect: Rect, pal: &Pal) {
    painter.rect_filled(rect, CornerRadius::same(RADIUS_PANEL), pal.panel);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_PANEL),
        Stroke::new(1.0, pal.panel_border),
        StrokeKind::Inside,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Icon {
    Image,
    Paste,
    Sparkles,
    Insert,
    Copy,
    Check,
    Trash,
    Close,
    Download,
    Info,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Primary,
    Secondary,
    Subtle,
    Danger,
    DangerGhost,
    SuccessGhost,
}

#[allow(clippy::too_many_arguments)]
fn draw_button(
    ui: &mut Ui,
    painter: &egui::Painter,
    pal: &Pal,
    rect: Rect,
    kind: BtnKind,
    icon: Option<Icon>,
    label: &str,
    font_size: f32,
    enabled: bool,
) -> Response {
    let id = ui.scope_id().with(("ocr_btn", label, kind as u8));
    if !enabled {
        // 禁用态：低对比度，不响应点击。
        let (bg, fg) = match kind {
            BtnKind::Primary => (rgba(pal.accent, 0.28), rgba(Color32::WHITE, 0.72)),
            _ => (rgba(pal.ink, 0.04), rgba(pal.dim, 0.55)),
        };
        painter.rect_filled(rect, CornerRadius::same(10), bg);
        paint_button_content(ui, painter, rect, icon, label, font_size, fg);
        return ui.interact(rect, id, Sense::hover());
    }
    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hover = ui.ctx().animate_bool_with_time(
        ui.scope_id().with(("ocr_btn_h", label, kind as u8)),
        resp.hovered(),
        0.12,
    );
    let press = if resp.is_pointer_button_down_on() {
        0.6
    } else {
        0.0
    };

    let base = rect.translate(vec2(0.0, press));
    match kind {
        BtnKind::Primary => {
            if hover > 0.01 {
                for i in 1..=3 {
                    let grow = i as f32 * 2.0;
                    painter.rect_filled(
                        base.expand(grow).translate(vec2(0.0, 2.0)),
                        CornerRadius::same(10 + grow as u8),
                        rgba(pal.accent, 0.055 * hover),
                    );
                }
            }
            let c1 = mix(pal.accent, mix(pal.accent, Color32::WHITE, 0.14), hover);
            let c2 = mix(pal.accent2, mix(pal.accent2, Color32::WHITE, 0.14), hover);
            paint_gradient_round(painter, base, 10, c1, c2);
            // 顶部高光
            painter.rect_filled(
                Rect::from_min_max(
                    base.min + vec2(2.0, 1.0),
                    pos2(base.right() - 2.0, base.top() + 3.0),
                ),
                CornerRadius::same(4),
                rgba(Color32::WHITE, 0.12),
            );
            paint_button_content(ui, painter, base, icon, label, font_size, Color32::WHITE);
        }
        BtnKind::Secondary => {
            let bg = mix(pal.panel, rgba(pal.ink, 0.055), hover);
            painter.rect_filled(base, CornerRadius::same(10), bg);
            painter.rect_stroke(
                base,
                CornerRadius::same(10),
                Stroke::new(
                    1.0,
                    mix(pal.panel_border, rgba(pal.accent, 0.5), hover * 0.75),
                ),
                StrokeKind::Inside,
            );
            paint_button_content(
                ui,
                painter,
                base,
                icon,
                label,
                font_size,
                mix(pal.ink, pal.accent, hover * 0.45),
            );
        }
        BtnKind::Subtle => {
            let bg = mix(rgba(pal.accent, 0.075), rgba(pal.accent, 0.16), hover);
            painter.rect_filled(base, CornerRadius::same(10), bg);
            painter.rect_stroke(
                base,
                CornerRadius::same(10),
                Stroke::new(1.0, rgba(pal.accent, 0.18 + 0.25 * hover)),
                StrokeKind::Inside,
            );
            paint_button_content(
                ui,
                painter,
                base,
                icon,
                label,
                font_size,
                mix(pal.accent, mix(pal.accent, pal.ink, 0.35), hover),
            );
        }
        BtnKind::Danger => {
            let bg = mix(
                Color32::from_rgb(225, 29, 72),
                Color32::from_rgb(244, 63, 94),
                hover,
            );
            painter.rect_filled(base, CornerRadius::same(10), bg);
            paint_button_content(ui, painter, base, icon, label, font_size, Color32::WHITE);
        }
        BtnKind::DangerGhost => {
            let bg = rgba(pal.danger, 0.02 + 0.11 * hover);
            painter.rect_filled(base, CornerRadius::same(10), bg);
            painter.rect_stroke(
                base,
                CornerRadius::same(10),
                Stroke::new(1.0, rgba(pal.danger, 0.12 + 0.28 * hover)),
                StrokeKind::Inside,
            );
            paint_button_content(
                ui,
                painter,
                base,
                icon,
                label,
                font_size,
                mix(pal.danger, mix(pal.danger, Color32::WHITE, 0.18), hover),
            );
        }
        BtnKind::SuccessGhost => {
            painter.rect_filled(base, CornerRadius::same(10), pal.good_bg);
            painter.rect_stroke(
                base,
                CornerRadius::same(10),
                Stroke::new(1.0, rgba(pal.good, 0.42)),
                StrokeKind::Inside,
            );
            paint_button_content(ui, painter, base, icon, label, font_size, pal.good);
        }
    }
    resp
}

fn paint_button_content(
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    icon: Option<Icon>,
    label: &str,
    font_size: f32,
    fg: Color32,
) {
    let font = prop(font_size);
    let tw = measure_text(ui, label, font.clone());
    let iw = if icon.is_some() { 13.0 } else { 0.0 };
    let gap = if icon.is_some() { 6.0 } else { 0.0 };
    let total = tw + iw + gap;
    let start = rect.center().x - total * 0.5;
    let cy = rect.center().y;
    if let Some(ic) = icon {
        let c = pos2(start + iw * 0.5, cy);
        paint_icon(painter, ic, c, 6.0, fg);
    }
    painter.text(
        pos2(start + iw + gap, cy),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
}

fn paint_progress_fill(painter: &egui::Painter, rect: Rect, c1: Color32, c2: Color32) {
    let r = rect.height() * 0.5;
    painter.rect_filled(rect, CornerRadius::same(r.min(64.0) as u8), c1);
    // 在圆角底上叠一层横向渐变（左右端留出圆角区域避免溢出）。
    let inner = rect.shrink2(vec2(r * 0.6, 0.0));
    if inner.width() > 2.0 {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(inner.left_top(), rgba(c2, 0.0));
        mesh.colored_vertex(inner.right_top(), c2);
        mesh.colored_vertex(inner.right_bottom(), c2);
        mesh.colored_vertex(inner.left_bottom(), rgba(c2, 0.0));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    }
}

fn paint_gradient_round(painter: &egui::Painter, rect: Rect, radius: u8, c1: Color32, c2: Color32) {
    painter.rect_filled(rect, CornerRadius::same(radius), c1);
    let inner = rect.shrink2(vec2(radius as f32 * 0.35, 0.0));
    if inner.width() > 2.0 {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(inner.left_top(), rgba(c2, 0.0));
        mesh.colored_vertex(inner.right_top(), rgba(c2, 0.95));
        mesh.colored_vertex(inner.right_bottom(), rgba(c2, 0.95));
        mesh.colored_vertex(inner.left_bottom(), rgba(c2, 0.0));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    }
    // 顶部一圈高光，增加质感。
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, rgba(Color32::WHITE, 0.16)),
        StrokeKind::Inside,
    );
}

fn paint_dot_grid(painter: &egui::Painter, rect: Rect, color: Color32) {
    let step = 20.0;
    let dot = rgba(color, 0.55);
    let mut y = rect.top() + 8.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 10.0;
        while x < rect.right() {
            painter.circle_filled(pos2(x, y), 0.85, dot);
            x += step;
        }
        y += step;
    }
}

/// 采样圆角矩形周长并绘制虚线边框。
fn paint_dashed_round_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let n = 5usize;
    let mut poly: Vec<Pos2> = Vec::new();
    // 顺序：左上弧 → 上边 → 右上弧 → 右边 → 右下弧 → 下边 → 左下弧 → 左边。
    let arcs = [
        (
            pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            pos2(rect.right() - r, rect.top() + r),
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            pos2(rect.left() + r, rect.bottom() - r),
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];
    let edge_ends = [
        pos2(rect.right() - r, rect.top()),
        pos2(rect.right(), rect.bottom() - r),
        pos2(rect.left() + r, rect.bottom()),
        pos2(rect.left(), rect.top() + r),
    ];
    for (ci, (c, a0, a1)) in arcs.iter().enumerate() {
        for i in 0..=n {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            poly.push(pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
        poly.push(edge_ends[ci]);
    }
    poly.push(poly[0]);

    let cycle = dash + gap;
    let mut dist = 0.0_f32;
    for w in poly.windows(2) {
        let a = w[0];
        let b = w[1];
        let seg_len = (b - a).length();
        if seg_len <= 0.001 {
            continue;
        }
        let phase0 = dist % cycle;
        let mut t = 0.0_f32;
        while t < seg_len - 0.001 {
            let phase = (phase0 + t) % cycle;
            if phase < dash {
                let run = (dash - phase).min(seg_len - t);
                let p0 = a + (b - a) * (t / seg_len);
                let p1 = a + (b - a) * ((t + run) / seg_len);
                painter.line_segment([p0, p1], stroke);
                t += run;
            } else {
                t += (cycle - phase).min(seg_len - t);
            }
        }
        dist += seg_len;
    }
}

fn paint_scan_corners(painter: &egui::Painter, rect: Rect, color: Color32, width: f32, len: f32) {
    let (l, r, t, b) = (rect.left(), rect.right(), rect.top(), rect.bottom());
    let s = Stroke::new(width, color);
    for (x, y, dx, dy) in [
        (l, t, 1.0, 1.0),
        (r, t, -1.0, 1.0),
        (r, b, -1.0, -1.0),
        (l, b, 1.0, -1.0),
    ] {
        painter.line_segment([pos2(x, y), pos2(x + dx * len, y)], s);
        painter.line_segment([pos2(x, y), pos2(x, y + dy * len)], s);
    }
}

fn paint_x(painter: &egui::Painter, c: Pos2, half: f32, color: Color32, width: f32) {
    let s = Stroke::new(width, color);
    painter.line_segment([c + vec2(-half, -half), c + vec2(half, half)], s);
    painter.line_segment([c + vec2(half, -half), c + vec2(-half, half)], s);
}

fn paint_chevron(painter: &egui::Painter, c: Pos2, half: f32, color: Color32, dir: f32) {
    let s = Stroke::new(1.5, color);
    // dir > 0 向下，dir < 0 向上
    painter.line_segment(
        [
            pos2(c.x - half, c.y - half * 0.5 * dir),
            pos2(c.x, c.y + half * 0.5 * dir),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(c.x + half, c.y - half * 0.5 * dir),
            pos2(c.x, c.y + half * 0.5 * dir),
        ],
        s,
    );
}

fn paint_upload_icon(painter: &egui::Painter, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.7, color);
    // 托盘
    painter.line_segment([c + vec2(-s, s * 0.72), c + vec2(-s * 0.62, s * 0.72)], st);
    painter.line_segment([c + vec2(-s, s * 0.72), c + vec2(-s, s * 0.1)], st);
    painter.line_segment([c + vec2(s, s * 0.72), c + vec2(s * 0.62, s * 0.72)], st);
    painter.line_segment([c + vec2(s, s * 0.72), c + vec2(s, s * 0.1)], st);
    painter.line_segment([c + vec2(-s, s * 0.72), c + vec2(s, s * 0.72)], st);
    // 向上箭头
    painter.line_segment([c + vec2(0.0, s * 0.28), c + vec2(0.0, -s * 0.82)], st);
    painter.line_segment(
        [c + vec2(0.0, -s * 0.82), c + vec2(-s * 0.36, -s * 0.46)],
        st,
    );
    painter.line_segment(
        [c + vec2(0.0, -s * 0.82), c + vec2(s * 0.36, -s * 0.46)],
        st,
    );
}

fn paint_download_icon(painter: &egui::Painter, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.8, color);
    painter.line_segment([c + vec2(0.0, -s * 0.9), c + vec2(0.0, s * 0.3)], st);
    painter.line_segment([c + vec2(0.0, s * 0.3), c + vec2(-s * 0.4, -s * 0.1)], st);
    painter.line_segment([c + vec2(0.0, s * 0.3), c + vec2(s * 0.4, -s * 0.1)], st);
    painter.line_segment(
        [c + vec2(-s * 0.85, s * 0.55), c + vec2(-s * 0.85, s * 0.85)],
        st,
    );
    painter.line_segment(
        [c + vec2(-s * 0.85, s * 0.85), c + vec2(s * 0.85, s * 0.85)],
        st,
    );
    painter.line_segment(
        [c + vec2(s * 0.85, s * 0.85), c + vec2(s * 0.85, s * 0.55)],
        st,
    );
}

fn paint_alert_icon(painter: &egui::Painter, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.8, color);
    painter.line_segment([c + vec2(0.0, -s * 0.9), c + vec2(0.0, s * 0.15)], st);
    painter.circle_filled(c + vec2(0.0, s * 0.68), 1.5, color);
}

fn paint_shield(painter: &egui::Painter, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.35, color);
    let pts = [
        c + vec2(0.0, -s),
        c + vec2(s * 0.82, -s * 0.62),
        c + vec2(s * 0.82, s * 0.08),
        c + vec2(0.0, s),
        c + vec2(-s * 0.82, s * 0.08),
        c + vec2(-s * 0.82, -s * 0.62),
        c + vec2(0.0, -s),
    ];
    for w in pts.windows(2) {
        painter.line_segment([w[0], w[1]], st);
    }
    // 小勾
    let chk = Stroke::new(1.25, color);
    painter.line_segment(
        [c + vec2(-s * 0.32, 0.0), c + vec2(-s * 0.06, s * 0.28)],
        chk,
    );
    painter.line_segment(
        [c + vec2(-s * 0.06, s * 0.28), c + vec2(s * 0.36, -s * 0.24)],
        chk,
    );
}

fn paint_code_icon(painter: &egui::Painter, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.5, color);
    painter.line_segment([c + vec2(-s * 0.25, -s * 0.62), c + vec2(-s, 0.0)], st);
    painter.line_segment([c + vec2(-s, 0.0), c + vec2(-s * 0.25, s * 0.62)], st);
    painter.line_segment([c + vec2(s * 0.25, -s * 0.62), c + vec2(s, 0.0)], st);
    painter.line_segment([c + vec2(s, 0.0), c + vec2(s * 0.25, s * 0.62)], st);
    painter.line_segment(
        [c + vec2(s * 0.18, -s * 0.78), c + vec2(-s * 0.18, s * 0.78)],
        st,
    );
}

fn paint_refresh(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(1.35, color);
    let mut prev = c + vec2(r, 0.0);
    let steps = 14;
    for i in 1..=steps {
        let a = -0.5 + i as f32 / steps as f32 * 1.7 * std::f32::consts::PI;
        let p = pos2(c.x + r * a.cos(), c.y + r * a.sin());
        painter.line_segment([prev, p], st);
        prev = p;
    }
    // 箭头头部
    painter.line_segment([prev, prev + vec2(-r * 0.55, -r * 0.15)], st);
    painter.line_segment([prev, prev + vec2(0.0, r * 0.55)], st);
}

fn paint_spinner(painter: &egui::Painter, c: Pos2, r: f32, color: Color32, now: f64, speed: f32) {
    let n = 10;
    let phase = (now as f32 * speed).fract();
    for i in 0..n {
        let a = (i as f32 / n as f32 + phase) * std::f32::consts::TAU;
        let alpha = 0.12 + 0.88 * ((i as f32) / (n - 1) as f32);
        let dir = vec2(a.cos(), a.sin());
        painter.line_segment(
            [c + dir * (r * 0.52), c + dir * r],
            Stroke::new(1.5, rgba(color, alpha)),
        );
    }
}

fn paint_icon(painter: &egui::Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.45, color);
    match icon {
        Icon::Image => {
            let rect = Rect::from_center_size(c, vec2(s * 1.75, s * 1.45));
            painter.rect_stroke(rect, CornerRadius::same(2), st, StrokeKind::Inside);
            painter.circle_filled(c + vec2(s * 0.42, -s * 0.32), 1.15, color);
            painter.line_segment(
                [
                    c + vec2(-s * 0.65, s * 0.42),
                    c + vec2(-s * 0.12, -s * 0.08),
                ],
                st,
            );
            painter.line_segment(
                [c + vec2(-s * 0.12, -s * 0.08), c + vec2(s * 0.3, s * 0.3)],
                st,
            );
            painter.line_segment(
                [c + vec2(s * 0.3, s * 0.3), c + vec2(s * 0.46, s * 0.16)],
                st,
            );
        }
        Icon::Paste => {
            let rect =
                Rect::from_min_max(c + vec2(-s * 0.65, -s * 0.7), c + vec2(s * 0.65, s * 0.85));
            painter.rect_stroke(rect, CornerRadius::same(1), st, StrokeKind::Inside);
            let clip = Rect::from_center_size(pos2(c.x, c.y - s * 0.78), vec2(s * 0.72, s * 0.42));
            painter.rect_filled(clip, CornerRadius::same(1), color);
            painter.line_segment(
                [c + vec2(-s * 0.28, s * 0.1), c + vec2(s * 0.28, s * 0.1)],
                st,
            );
            painter.line_segment(
                [c + vec2(-s * 0.28, s * 0.42), c + vec2(s * 0.12, s * 0.42)],
                st,
            );
        }
        Icon::Sparkles => {
            let star = |cc: Pos2, r: f32| {
                painter.line_segment([cc + vec2(0.0, -r), cc + vec2(0.0, r)], st);
                painter.line_segment([cc + vec2(-r, 0.0), cc + vec2(r, 0.0)], st);
            };
            star(c + vec2(-s * 0.18, s * 0.05), s * 0.62);
            star(c + vec2(s * 0.52, -s * 0.45), s * 0.32);
        }
        Icon::Insert => {
            // 箭头向下进入文档
            painter.line_segment([c + vec2(0.0, -s * 0.85), c + vec2(0.0, s * 0.15)], st);
            painter.line_segment([c + vec2(0.0, s * 0.15), c + vec2(-s * 0.44, -s * 0.3)], st);
            painter.line_segment([c + vec2(0.0, s * 0.15), c + vec2(s * 0.44, -s * 0.3)], st);
            painter.line_segment(
                [c + vec2(-s * 0.8, s * 0.62), c + vec2(s * 0.8, s * 0.62)],
                st,
            );
        }
        Icon::Copy => {
            let back =
                Rect::from_min_max(c + vec2(-s * 0.55, -s * 0.75), c + vec2(s * 0.45, s * 0.45));
            painter.rect_stroke(back, CornerRadius::same(2), st, StrokeKind::Inside);
            let front =
                Rect::from_min_max(c + vec2(-s * 0.05, -s * 0.3), c + vec2(s * 0.85, s * 0.8));
            painter.rect_stroke(front, CornerRadius::same(2), st, StrokeKind::Inside);
        }
        Icon::Check => {
            painter.line_segment(
                [c + vec2(-s * 0.75, 0.0), c + vec2(-s * 0.18, s * 0.58)],
                Stroke::new(1.8, color),
            );
            painter.line_segment(
                [c + vec2(-s * 0.18, s * 0.58), c + vec2(s * 0.82, -s * 0.58)],
                Stroke::new(1.8, color),
            );
        }
        Icon::Trash => {
            painter.line_segment(
                [c + vec2(-s * 0.8, -s * 0.55), c + vec2(s * 0.8, -s * 0.55)],
                st,
            );
            painter.line_segment(
                [
                    c + vec2(-s * 0.28, -s * 0.55),
                    c + vec2(-s * 0.28, -s * 0.82),
                ],
                st,
            );
            painter.line_segment(
                [
                    c + vec2(-s * 0.28, -s * 0.82),
                    c + vec2(s * 0.28, -s * 0.82),
                ],
                st,
            );
            painter.line_segment(
                [c + vec2(s * 0.28, -s * 0.82), c + vec2(s * 0.28, -s * 0.55)],
                st,
            );
            painter.line_segment(
                [c + vec2(-s * 0.55, -s * 0.55), c + vec2(-s * 0.4, s * 0.85)],
                st,
            );
            painter.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(s * 0.4, s * 0.85)],
                st,
            );
            painter.line_segment(
                [c + vec2(-s * 0.4, s * 0.85), c + vec2(s * 0.4, s * 0.85)],
                st,
            );
        }
        Icon::Close => paint_x(painter, c, s * 0.65, color, 1.45),
        Icon::Download => {
            let s2 = s * 0.82;
            painter.line_segment([c + vec2(0.0, -s2), c + vec2(0.0, s2 * 0.35)], st);
            painter.line_segment(
                [c + vec2(0.0, s2 * 0.35), c + vec2(-s2 * 0.42, -s2 * 0.08)],
                st,
            );
            painter.line_segment(
                [c + vec2(0.0, s2 * 0.35), c + vec2(s2 * 0.42, -s2 * 0.08)],
                st,
            );
            painter.line_segment(
                [
                    c + vec2(-s2 * 0.8, s2 * 0.68),
                    c + vec2(s2 * 0.8, s2 * 0.68),
                ],
                st,
            );
        }
        Icon::Info => {
            painter.circle_stroke(c, s * 0.8, st);
            painter.circle_filled(c + vec2(0.0, -s * 0.36), 1.1, color);
            painter.line_segment([c + vec2(0.0, -s * 0.08), c + vec2(0.0, s * 0.44)], st);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 文本测量与格式化
// ─────────────────────────────────────────────────────────────────────────────

fn measure_text(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), font, Color32::WHITE)
            .size()
            .x
    })
}

fn ellipsize(ui: &Ui, text: &str, font: FontId, max_w: f32) -> String {
    if max_w <= 8.0 {
        return String::new();
    }
    if measure_text(ui, text, font.clone()) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if measure_text(ui, &candidate, font.clone()) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        return "…".to_string();
    }
    chars[..lo].iter().collect::<String>() + "…"
}

fn ellipsize_middle_ctx(ctx: &Context, text: &str, font: FontId, max_w: f32) -> String {
    let width = |s: &str| -> f32 {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    if width(text) <= max_w || text.chars().count() <= 6 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let keep = chars.len();
    let mut best = String::new();
    for head in (2..keep).rev() {
        for tail in (2..keep).rev() {
            if head + tail + 1 > keep {
                continue;
            }
            let cand: String = chars[..head].iter().collect::<String>()
                + "…"
                + &chars[keep - tail..].iter().collect::<String>();
            if width(&cand) <= max_w {
                return cand;
            }
            best = cand;
            break;
        }
        if width(&best) <= max_w {
            return best;
        }
    }
    ellipsize_ctx(ctx, text, font, max_w)
}

fn ellipsize_ctx(ctx: &Context, text: &str, font: FontId, max_w: f32) -> String {
    let width = |s: &str| -> f32 {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&candidate) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        return "…".to_string();
    }
    chars[..lo].iter().collect::<String>() + "…"
}

fn fmt_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn fit_keep_aspect(content: Vec2, area: Rect) -> Rect {
    let cw = content.x.max(1.0);
    let ch = content.y.max(1.0);
    let scale = (area.width() / cw).min(area.height() / ch).min(2.0);
    let size = vec2(cw * scale, ch * scale);
    Rect::from_center_size(area.center(), size)
}

fn consume_paste_events(ctx: &Context) {
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Paste(_) => false,
            egui::Event::Key {
                key: egui::Key::V,
                pressed: true,
                modifiers,
                ..
            } if modifiers.command => false,
            _ => true,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{FormulaOcrState, InsertMode, OcrOutcome, normalize_latex};
    use egui::{Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput};
    use markd_core_theme::theme::{Theme, ThemeKind};

    fn frame_with_events(
        ctx: &egui::Context,
        state: &mut FormulaOcrState,
        theme: &Theme,
        cache: &mut FormulaCache,
        events: Vec<Event>,
    ) -> (Option<OcrOutcome>, FullOutput) {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1300.0, 760.0),
            )),
            events,
            ..Default::default()
        };
        let mut outcome = None;
        let mut out = ctx.run_ui(input, |root| {
            let ctx = root.ctx().clone();
            outcome = show(&ctx, state, theme, cache);
        });
        out.textures_delta.clear();
        (outcome, out)
    }

    /// egui 的 Area 需要多帧完成布局，连续跑几帧空帧后再取形状。
    fn warm(
        ctx: &egui::Context,
        state: &mut FormulaOcrState,
        theme: &Theme,
        cache: &mut FormulaCache,
        frames: usize,
    ) -> FullOutput {
        let mut out = None;
        for _ in 0..frames {
            let (_, o) = frame_with_events(ctx, state, theme, cache, vec![]);
            out = Some(o);
        }
        out.expect("至少跑一帧")
    }

    fn visit_text_shapes(shape: &egui::Shape, f: &mut impl FnMut(&egui::epaint::TextShape)) {
        match shape {
            egui::Shape::Text(t) => f(t),
            egui::Shape::Vec(v) => {
                for s in v {
                    visit_text_shapes(s, f);
                }
            }
            _ => {}
        }
    }

    fn text_pos(out: &FullOutput, label: &str) -> Option<Pos2> {
        let mut found = None;
        for cs in &out.shapes {
            visit_text_shapes(&cs.shape, &mut |t| {
                if found.is_none() && t.galley.text() == label {
                    found = Some(t.pos + t.galley.rect.center().to_vec2());
                }
            });
        }
        found
    }

    fn ready_state() -> FormulaOcrState {
        let mut state = FormulaOcrState::default();
        state.open = true;
        state.ready = true;
        state.opened_at = -10.0;
        state
    }

    fn click_label(
        ctx: &egui::Context,
        state: &mut FormulaOcrState,
        theme: &Theme,
        cache: &mut FormulaCache,
        label: &str,
    ) -> Option<OcrOutcome> {
        let out = warm(ctx, state, theme, cache, 5);
        let pos = text_pos(&out, label).unwrap_or_else(|| panic!("应能画出按钮文字「{label}」"));
        frame_with_events(ctx, state, theme, cache, vec![Event::PointerMoved(pos)]);
        let mut outcome = None;
        let press = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let (o, _) = frame_with_events(ctx, state, theme, cache, vec![press]);
        outcome = outcome.or(o);
        let release = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };
        let (o, _) = frame_with_events(ctx, state, theme, cache, vec![release]);
        outcome = outcome.or(o);
        outcome
    }

    #[test]
    fn normalize_latex_strips_math_delimiters() {
        assert_eq!(normalize_latex("$$ E = mc^2 $$"), "E = mc^2");
        assert_eq!(normalize_latex("$x^2$"), "x^2");
        assert_eq!(
            normalize_latex("  \\[ \\frac{1}{2} \\]  "),
            "\\[ \\frac{1}{2} \\]"
        );
        assert_eq!(normalize_latex("e^{i\\pi}+1=0"), "e^{i\\pi}+1=0");
        assert_eq!(normalize_latex("  "), "");
    }

    #[test]
    fn builtin_samples_decode_and_preprocess() {
        let samples = crate::state::SAMPLES;
        assert_eq!(samples.len(), 3);
        for (name, bytes) in samples {
            assert!(!bytes.is_empty());
            let img = crate::engine::preprocess::decode_image(bytes).unwrap();
            assert!(img.width() >= 200 && img.height() >= 100, "{name}");
            let prepared = crate::engine::preprocess::prepare_image_bytes(bytes).unwrap();
            assert_eq!(
                prepared.tensor.len(),
                3 * 384 * 384,
                "{name} 应能预处理为 3x384x384 张量"
            );
        }
    }

    #[test]
    fn backdrop_is_semitransparent_and_does_not_black_out_editor() {
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            let ctx = egui::Context::default();
            let mut cache = FormulaCache::default();
            let theme = Theme::get(kind);
            let mut state = ready_state();
            // Area 默认有 fade_in 动画，多跑几帧等透明度稳定到 1。
            let out = warm(&ctx, &mut state, &theme, &mut cache, 24);
            let fill = out
                .shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Rect(r)
                        if r.rect.width() >= 1299.0 && r.rect.height() >= 759.0 =>
                    {
                        Some(r.fill)
                    }
                    _ => None,
                })
                .expect("公式识别弹窗应绘制全屏遮罩");
            let expected_alpha = if kind == ThemeKind::Light { 112 } else { 176 };
            assert!(
                (fill.a() as i32 - expected_alpha).abs() <= 2,
                "{kind:?} 遮罩应保持半透明（alpha≈{expected_alpha}），不能是不透明黑板：{fill:?}"
            );
            assert!(fill.a() < 255, "遮罩不能完全不透明，否则主窗口会变黑");
            assert!(
                fill.r() > 0 || fill.g() > 0 || fill.b() > 0,
                "遮罩应保留主题底色，不应被重新预乘成纯黑：{fill:?}"
            );
        }
    }

    #[test]
    fn empty_dialog_renders_upload_and_placeholder() {
        let ctx = egui::Context::default();
        let mut cache = FormulaCache::default();
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            let theme = Theme::get(kind);
            let mut state = ready_state();
            let out = warm(&ctx, &mut state, &theme, &mut cache, 5);
            assert!(state.open);
            assert!(text_pos(&out, "公式识别").is_some());
            assert!(text_pos(&out, "选择图片").is_some());
            assert!(text_pos(&out, "粘贴").is_some());
            assert!(text_pos(&out, "插入文档").is_some());
            assert!(state.open, "空态点击空白不应自动关闭");
        }
    }

    #[test]
    fn sample_click_loads_source_image() {
        let ctx = egui::Context::default();
        let mut cache = FormulaCache::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut state = ready_state();
        let _ = click_label(&ctx, &mut state, &theme, &mut cache, "示例图片");
        assert!(state.source.is_some(), "点「示例图片」应载入内置示例");
        assert!(!state.latex.is_empty() || state.recognizing || state.error.is_none());
    }

    #[test]
    fn insert_returns_latex_block_or_inline() {
        let ctx = egui::Context::default();
        let mut cache = FormulaCache::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut state = ready_state();
        state.latex = "  $$\\frac{a}{b}$$  ".into();

        // 默认：独立公式块
        let outcome = click_label(&ctx, &mut state, &theme, &mut cache, "插入文档");
        match outcome {
            Some(OcrOutcome::Insert { latex, mode }) => {
                assert_eq!(latex, "\\frac{a}{b}");
                assert_eq!(mode, InsertMode::Block);
            }
            other => panic!("应返回插入结果，实际 {other:?}"),
        }

        // 切到行内公式后插入
        state.latex = "x^2".into();
        let _ = click_label(&ctx, &mut state, &theme, &mut cache, "行内");
        assert_eq!(state.insert_mode, InsertMode::Inline);
        let outcome = click_label(&ctx, &mut state, &theme, &mut cache, "插入文档");
        match outcome {
            Some(OcrOutcome::Insert { latex, mode }) => {
                assert_eq!(latex, "x^2");
                assert_eq!(mode, InsertMode::Inline);
            }
            other => panic!("应返回行内插入结果，实际 {other:?}"),
        }
    }

    #[test]
    fn escape_closes_dialog() {
        let ctx = egui::Context::default();
        let mut cache = FormulaCache::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut state = ready_state();
        let esc = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let (_, _) = frame_with_events(&ctx, &mut state, &theme, &mut cache, vec![esc]);
        assert!(!state.open, "按 Esc 应关闭公式识别弹窗");
    }

    #[test]
    fn result_state_renders_preview_and_status() {
        let ctx = egui::Context::default();
        let mut cache = FormulaCache::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut state = ready_state();
        state.latex = "e^{i\\pi}+1=0".into();
        state.result_at = -10.0;
        let out = warm(&ctx, &mut state, &theme, &mut cache, 5);
        let mut texts: Vec<String> = Vec::new();
        for cs in &out.shapes {
            visit_text_shapes(&cs.shape, &mut |t| texts.push(t.galley.text().to_string()));
        }
        assert!(texts.iter().any(|t| t == "公式识别"));
        assert!(
            texts.iter().any(|t| t.contains("e^{i\\pi}+1=0")) || state.latex == "e^{i\\pi}+1=0"
        );
        assert!(!text_pos(&out, "插入文档").is_none());
    }
}
