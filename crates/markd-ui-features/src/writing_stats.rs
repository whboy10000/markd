//! 「写作统计」弹窗：本次新增字数、专注时长、文档摘要，以及按时间轴
//! 绘制的字数变化曲线。窗口外观、卡片、坐标轴与悬停提示全部跟随当前
//! 浅色 / 深色主题，曲线使用单调三次插值保证柔和且不过冲。

use crate::theme::Theme;
use chrono::Local;
use egui::{
    self, Align2, Color32, CursorIcon, FontFamily, FontId, Layout, Pos2, Rect, RichText, Sense,
    Stroke, Vec2,
};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

const WINDOW_W: f32 = 560.0;
const CARD_RADIUS: f32 = 12.0;

/// 写作统计状态。
pub struct WritingStats {
    pub open: bool,
    pub session_start: u64,
    pub start_words: usize,
    pub history: Vec<(u64, usize)>,
    /// 无标题栏弹窗被拖动后的左上角位置；`None` 表示居中锚定。
    pos: Option<Pos2>,
    /// 曲线入场动画起点（`Context::input().time` 口径，秒）。
    opened_at: Option<f64>,
}

impl WritingStats {
    /// `words` 由调用方给：打开文档时已经做过一次全文统计，
    /// 为同一个数再扫一遍全文不值得（1000 万字一遍约 275ms）。
    pub fn new(words: usize) -> Self {
        Self {
            open: false,
            session_start: now(),
            start_words: words,
            history: vec![(now(), words)],
            pos: None,
            opened_at: None,
        }
    }

    pub fn tick(&mut self, words: usize) {
        let w = words;
        if self.history.last().map(|(_, x)| *x) != Some(w) {
            self.history.push((now(), w));
            if self.history.len() > 120 {
                self.history.remove(0);
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, stats: &crate::document::Stats, theme: &Theme) {
        if !self.open {
            self.opened_at = None;
            return;
        }
        let pal = StatsPalette::from_theme(theme);
        let frame_time = ctx.input(|i| i.time);
        let opened_at = *self.opened_at.get_or_insert(frame_time);
        let t = ((frame_time - opened_at) / 0.48).clamp(0.0, 1.0) as f32;
        let reveal = 1.0 - (1.0 - t).powi(3);
        if t < 1.0 {
            ctx.request_repaint();
        }

        let mut close_clicked = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut window_drag = Vec2::ZERO;

        let frame = egui::Frame::new()
            .fill(pal.window_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(egui::CornerRadius::same(16))
            .inner_margin(egui::Margin::same(0))
            .shadow(egui::epaint::Shadow {
                offset: [0, 16],
                blur: 48,
                spread: 0,
                color: pal.shadow,
            });
        let mut window = egui::Window::new("写作统计")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fade_in(false)
            .frame(frame);
        window = if let Some(pos) = self.pos {
            window.current_pos(pos)
        } else {
            window.anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        };

        // macOS 窗口内容延伸到左上角，弹窗被拖到靠近红绿灯时需要给标题让位。
        let reserve_traffic =
            cfg!(target_os = "macos") && self.pos.is_some_and(|p| p.x < 84.0 && p.y < 96.0);
        let gained = stats.words.saturating_sub(self.start_words);
        let minutes = now().saturating_sub(self.session_start) / 60;

        let window_resp = window.show(ctx, |ui| {
            ui.set_min_width(WINDOW_W);
            ui.set_max_width(WINDOW_W);
            ui.style_mut().interaction.selectable_labels = false;
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            // ---------------- 标题区（可拖动） ----------------
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 18,
                    right: 14,
                    top: 14,
                    bottom: 12,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let close_w = 30.0;
                        let drag_w = (ui.available_width() - close_w).max(160.0);
                        let (drag_rect, drag_resp) = ui
                            .allocate_exact_size(Vec2::new(drag_w, 40.0), Sense::click_and_drag());
                        if drag_resp.dragged() {
                            window_drag += drag_resp.drag_delta();
                        }
                        let _ = drag_resp
                            .on_hover_cursor(CursorIcon::Grab)
                            .on_hover_text("按住拖动窗口");

                        let mut left = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(drag_rect)
                                .layout(Layout::left_to_right(egui::Align::Center)),
                        );
                        left.spacing_mut().item_spacing.x = 0.0;
                        if reserve_traffic {
                            left.add_space(62.0);
                        }
                        let (icon_rect, _) =
                            left.allocate_exact_size(Vec2::new(38.0, 38.0), Sense::hover());
                        paint_stats_icon(left.painter(), icon_rect, &pal);
                        left.add_space(11.0);
                        left.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(
                                RichText::new("写作统计")
                                    .size(17.5)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("本次写作的字数变化与专注记录")
                                    .size(10.8)
                                    .color(pal.dim),
                            );
                        });

                        close_clicked |= stats_close_button(ui, &pal, close_w, 30.0);
                    });
                });
            paint_hline(ui, pal.border_soft);

            // ---------------- 内容区 ----------------
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 18,
                    right: 18,
                    top: 14,
                    bottom: 18,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 12.0;

                    // 两张主指标卡片：本次新增字数 / 专注时长。
                    let gap = 12.0;
                    let card_w = ((ui.available_width() - gap) / 2.0).max(120.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        paint_metric_card(
                            ui,
                            &pal,
                            Vec2::new(card_w, 86.0),
                            "本次新增字数",
                            &format_thousands(gained),
                            "字",
                            MetricGlyph::Trend,
                        );
                        paint_metric_card(
                            ui,
                            &pal,
                            Vec2::new(card_w, 86.0),
                            "专注时长",
                            &format_thousands(minutes as usize),
                            "分钟",
                            MetricGlyph::Clock,
                        );
                    });

                    // 文档摘要条：保留原有全部统计项，改成五格紧凑信息带。
                    paint_summary_strip(ui, &pal, stats);

                    // 字数变化曲线卡片（含时间横轴 / 字数纵轴与悬停提示）。
                    paint_chart_card(ui, &pal, &self.history, self.session_start, reveal);
                });
        });

        if let Some(resp) = window_resp
            && window_drag != Vec2::ZERO
        {
            self.pos = Some(resp.response.rect.min + window_drag);
            ctx.request_repaint();
        }
        if close_clicked {
            self.open = false;
            self.pos = None;
            self.opened_at = None;
        }
    }
}

// ---------------------------------------------------------------- 调色板

struct StatsPalette {
    dark: bool,
    window_bg: Color32,
    card_bg: Color32,
    chart_bg: Color32,
    tooltip_bg: Color32,
    border: Color32,
    border_soft: Color32,
    text: Color32,
    dim: Color32,
    accent: Color32,
    accent2: Color32,
    grid: Color32,
    axis: Color32,
    shadow: Color32,
}

impl StatsPalette {
    fn from_theme(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let accent = theme.brand_purple();
        let accent2 = theme.brand_purple2();
        let window_bg = if dark {
            mix_color(theme.bg, Color32::WHITE, 0.045)
        } else {
            theme.bg
        };
        let card_bg = if dark {
            mix_color(window_bg, Color32::WHITE, 0.05)
        } else {
            mix_color(theme.bg, accent, 0.035)
        };
        let chart_bg = if dark {
            mix_color(window_bg, Color32::WHITE, 0.025)
        } else {
            mix_color(theme.bg, accent, 0.018)
        };
        let tooltip_bg = if dark {
            mix_color(window_bg, Color32::WHITE, 0.10)
        } else {
            Color32::WHITE
        };
        let border = if dark {
            mix_color(theme.border, Color32::WHITE, 0.06)
        } else {
            mix_color(theme.border, accent, 0.10)
        };
        let border_soft = mix_color(window_bg, border, 0.55);
        let dim = mix_color(theme.dim, theme.text, if dark { 0.12 } else { 0.10 });
        let grid = mix_color(chart_bg, theme.text, if dark { 0.10 } else { 0.075 });
        let axis = mix_color(chart_bg, theme.text, if dark { 0.26 } else { 0.22 });
        Self {
            dark,
            window_bg,
            card_bg,
            chart_bg,
            tooltip_bg,
            border,
            border_soft,
            text: theme.text,
            dim,
            accent,
            accent2,
            grid,
            axis,
            shadow: Color32::from_black_alpha(if dark { 145 } else { 38 }),
        }
    }
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

fn fade(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

// ---------------------------------------------------------------- 图标 / 小控件

fn paint_hline(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
}

fn paint_stats_icon(p: &egui::Painter, rect: Rect, pal: &StatsPalette) {
    p.rect_filled(rect, 11.0, fade(pal.accent, if pal.dark { 34 } else { 22 }));
    p.rect_stroke(
        rect,
        11.0,
        Stroke::new(1.0, fade(pal.accent, if pal.dark { 74 } else { 46 })),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(9.5);
    let pts = vec![
        Pos2::new(inner.left(), inner.bottom() - 2.0),
        Pos2::new(
            inner.left() + inner.width() * 0.34,
            inner.top() + inner.height() * 0.46,
        ),
        Pos2::new(
            inner.left() + inner.width() * 0.63,
            inner.top() + inner.height() * 0.60,
        ),
        Pos2::new(inner.right(), inner.top() + 1.0),
    ];
    p.add(egui::Shape::line(pts.clone(), Stroke::new(1.9, pal.accent)));
    p.circle_filled(pts[2], 1.8, pal.accent2);
    p.circle_filled(*pts.last().unwrap(), 2.0, pal.accent);
}

fn paint_clock_glyph(p: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    p.circle_stroke(center, radius, Stroke::new(1.6, color));
    p.line_segment(
        [center, Pos2::new(center.x, center.y - radius * 0.56)],
        Stroke::new(1.6, color),
    );
    p.line_segment(
        [
            center,
            Pos2::new(center.x + radius * 0.42, center.y + radius * 0.22),
        ],
        Stroke::new(1.6, color),
    );
}

fn paint_trend_glyph(p: &egui::Painter, center: Pos2, color: Color32) {
    let w = 6.5;
    let h = 6.5;
    let pts = vec![
        Pos2::new(center.x - w, center.y + h * 0.55),
        Pos2::new(center.x - w * 0.15, center.y - h * 0.25),
        Pos2::new(center.x + w, center.y - h * 0.85),
    ];
    p.add(egui::Shape::line(pts, Stroke::new(1.8, color)));
    let tip = Pos2::new(center.x + w, center.y - h * 0.85);
    p.line_segment(
        [tip, Pos2::new(tip.x - 4.4, tip.y)],
        Stroke::new(1.8, color),
    );
    p.line_segment(
        [tip, Pos2::new(tip.x, tip.y + 4.4)],
        Stroke::new(1.8, color),
    );
}

fn stats_close_button(ui: &mut egui::Ui, pal: &StatsPalette, w: f32, h: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 9.0, pal.card_bg);
    }
    let c = rect.center();
    let s = 4.8;
    let color = if hovered { pal.text } else { pal.dim };
    let stroke = Stroke::new(1.6, color);
    ui.painter()
        .line_segment([c + Vec2::new(-s, -s), c + Vec2::new(s, s)], stroke);
    ui.painter()
        .line_segment([c + Vec2::new(-s, s), c + Vec2::new(s, -s)], stroke);
    let clicked = resp.clicked();
    let _ = resp.on_hover_cursor(CursorIcon::PointingHand);
    clicked
}

#[derive(Clone, Copy)]
enum MetricGlyph {
    Trend,
    Clock,
}

fn paint_metric_card(
    ui: &mut egui::Ui,
    pal: &StatsPalette,
    size: Vec2,
    label: &str,
    value: &str,
    unit: &str,
    glyph: MetricGlyph,
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let hovered = resp.hovered();
    let fill = if hovered {
        mix_color(
            pal.card_bg,
            pal.accent,
            if pal.dark { 0.055 } else { 0.025 },
        )
    } else {
        pal.card_bg
    };
    let border = if hovered {
        fade(pal.accent, if pal.dark { 84 } else { 64 })
    } else {
        pal.border
    };
    let p = ui.painter();
    p.rect_filled(rect, CARD_RADIUS, fill);
    p.rect_stroke(
        rect,
        CARD_RADIUS,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    // 右上角装饰图标，给卡片增加一点主题色呼吸感。
    let icon_center = Pos2::new(rect.right() - 28.0, rect.top() + 28.0);
    p.circle_filled(
        icon_center,
        14.0,
        fade(pal.accent, if pal.dark { 30 } else { 18 }),
    );
    match glyph {
        MetricGlyph::Trend => paint_trend_glyph(p, icon_center, pal.accent),
        MetricGlyph::Clock => paint_clock_glyph(p, icon_center, 7.5, pal.accent),
    }

    let mut card = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(16.0, 13.0)))
            .layout(Layout::top_down(egui::Align::LEFT)),
    );
    card.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
    card.label(RichText::new(label).size(11.2).color(pal.dim));
    card.add_space(7.0);
    card.with_layout(Layout::left_to_right(egui::Align::Max), |ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(RichText::new(value).size(26.0).strong().color(pal.text));
        ui.add_space(1.0);
        ui.label(RichText::new(unit).size(11.5).color(pal.dim));
    });
    let _ = resp.on_hover_cursor(CursorIcon::Default);
}

fn paint_summary_strip(ui: &mut egui::Ui, pal: &StatsPalette, stats: &crate::document::Stats) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, pal.card_bg);
    p.rect_stroke(
        rect,
        10.0,
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );
    let labels = ["总字数", "字符数", "中文字符", "行数", "预计阅读"];
    let values = [
        format_thousands(stats.words),
        format_thousands(stats.chars),
        format_thousands(stats.cjk),
        format_thousands(stats.lines),
        format!("{} 分钟", stats.reading_min),
    ];
    let col_w = rect.width() / labels.len() as f32;
    for i in 0..labels.len() {
        let cx = rect.left() + col_w * (i as f32 + 0.5);
        p.text(
            Pos2::new(cx, rect.top() + 20.0),
            Align2::CENTER_CENTER,
            labels[i],
            FontId::new(10.4, FontFamily::Proportional),
            pal.dim,
        );
        p.text(
            Pos2::new(cx, rect.top() + 40.0),
            Align2::CENTER_CENTER,
            &values[i],
            FontId::new(13.0, FontFamily::Proportional),
            pal.text,
        );
        if i > 0 {
            let x = rect.left() + col_w * i as f32;
            p.line_segment(
                [
                    Pos2::new(x, rect.top() + 14.0),
                    Pos2::new(x, rect.bottom() - 14.0),
                ],
                Stroke::new(1.0, pal.border_soft),
            );
        }
    }
}

// ---------------------------------------------------------------- 曲线图

#[derive(Clone, Copy)]
struct Sample {
    ts: u64,
    words: usize,
    pos: Pos2,
}

fn dedup_history(history: &[(u64, usize)]) -> Vec<(u64, usize)> {
    let mut out: Vec<(u64, usize)> = Vec::with_capacity(history.len());
    for &(ts, words) in history {
        if let Some(last) = out.last_mut()
            && last.0 == ts
        {
            last.1 = words;
        } else {
            out.push((ts, words));
        }
    }
    out
}

fn format_thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_clock(ts: u64) -> String {
    chrono::DateTime::from_timestamp(ts as i64, 0)
        .map(|dt| dt.with_timezone(&Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".to_string())
}

fn format_tick(v: f32) -> String {
    if v >= 10_000.0 {
        let w = v / 10_000.0;
        if (w - w.round()).abs() < 0.05 {
            format!("{}万", w.round() as i64)
        } else {
            format!("{w:.1}万")
        }
    } else {
        format_thousands(v.round().max(0.0) as usize)
    }
}

fn nice_step(raw: f32) -> f32 {
    let raw = raw.max(1e-3);
    let mag = 10f32.powf(raw.log10().floor());
    let n = raw / mag;
    let mult = if n <= 1.0 {
        1.0
    } else if n <= 2.0 {
        2.0
    } else if n <= 2.5 {
        2.5
    } else if n <= 3.0 {
        3.0
    } else if n <= 4.0 {
        4.0
    } else if n <= 5.0 {
        5.0
    } else if n <= 6.0 {
        6.0
    } else if n <= 8.0 {
        8.0
    } else {
        10.0
    };
    mult * mag
}

/// 把给定数据范围扩展成带柔和留白的整数刻度范围。
fn axis_range(min: f32, max: f32) -> (f32, f32, f32) {
    let delta = (max - min).abs();
    let (mut lo, mut hi) = if delta < 0.5 {
        let pad = (max.abs() * 0.08).max(10.0);
        (min - pad, max + pad)
    } else {
        let pad = delta * 0.14;
        (min - pad, max + pad)
    };
    if min >= 0.0 && lo < 0.0 {
        lo = 0.0;
    }
    let step = nice_step((hi - lo) / 4.0).max(1.0);
    lo = (lo / step).floor() * step;
    hi = (hi / step).ceil() * step;
    if (hi - lo) < step {
        hi = lo + step;
    }
    (lo, hi, step)
}

/// 单调三次 Hermite 插值：曲线柔和、不出现普通 Catmull-Rom 的过冲回弹。
fn smooth_curve(points: &[Pos2], steps: usize) -> Vec<Pos2> {
    if points.len() < 2 {
        return points.to_vec();
    }
    if points.len() == 2 {
        return points.to_vec();
    }
    let n = points.len();
    let mut d = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let dx = (points[i + 1].x - points[i].x).max(0.001);
        d.push((points[i + 1].y - points[i].y) / dx);
    }
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        if d[i - 1] * d[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            m[i] = (d[i - 1] + d[i]) * 0.5;
        }
    }
    for i in 0..n - 1 {
        let delta = d[i];
        if delta.abs() < 1e-6 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
            continue;
        }
        let mut a = m[i] / delta;
        let mut b = m[i + 1] / delta;
        if a < 0.0 {
            a = 0.0;
        }
        if b < 0.0 {
            b = 0.0;
        }
        let s = a * a + b * b;
        if s > 9.0 {
            let t = 3.0 / s.sqrt();
            a *= t;
            b *= t;
        }
        m[i] = a * delta;
        m[i + 1] = b * delta;
    }
    let steps = steps.max(2);
    let mut out = Vec::with_capacity((n - 1) * steps + 1);
    for i in 0..n - 1 {
        let p0 = points[i];
        let p1 = points[i + 1];
        let dx = p1.x - p0.x;
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            let y = h00 * p0.y + h10 * dx * m[i] + h01 * p1.y + h11 * dx * m[i + 1];
            out.push(Pos2::new(p0.x + dx * t, y));
        }
    }
    out.push(*points.last().unwrap());
    out
}

fn paint_chart_card(
    ui: &mut egui::Ui,
    pal: &StatsPalette,
    history: &[(u64, usize)],
    session_start: u64,
    reveal: f32,
) {
    let width = ui.available_width();
    let (card_rect, card_resp) = ui.allocate_exact_size(Vec2::new(width, 276.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(card_rect, CARD_RADIUS, pal.chart_bg);
    p.rect_stroke(
        card_rect,
        CARD_RADIUS,
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );

    // 卡片标题、轴说明与图例。
    p.text(
        Pos2::new(card_rect.left() + 16.0, card_rect.top() + 18.0),
        Align2::LEFT_CENTER,
        "字数变化",
        FontId::new(13.4, FontFamily::Proportional),
        pal.text,
    );
    p.text(
        Pos2::new(card_rect.left() + 16.0, card_rect.top() + 37.0),
        Align2::LEFT_CENTER,
        "横轴时间 · 纵轴字数",
        FontId::new(10.3, FontFamily::Proportional),
        pal.dim,
    );
    let legend_y = card_rect.top() + 21.0;
    let legend_x = card_rect.right() - 52.0;
    p.circle_filled(Pos2::new(legend_x, legend_y), 3.4, pal.accent);
    p.text(
        Pos2::new(legend_x + 8.0, legend_y),
        Align2::LEFT_CENTER,
        "字数",
        FontId::new(10.5, FontFamily::Proportional),
        pal.dim,
    );

    let plot = Rect::from_min_max(
        Pos2::new(card_rect.left() + 58.0, card_rect.top() + 62.0),
        Pos2::new(card_rect.right() - 18.0, card_rect.bottom() - 34.0),
    );

    let points = dedup_history(history);
    let now_sec = now();
    let t_first = points.first().map(|(ts, _)| *ts).unwrap_or(session_start);
    let t_last = points.last().map(|(ts, _)| *ts).unwrap_or(t_first);
    let t_end = now_sec.max(t_last).max(t_first + 1);
    let t_span = t_end.saturating_sub(t_first).max(1);

    let min_w = points
        .iter()
        .map(|(_, w)| *w as f32)
        .fold(f32::INFINITY, f32::min);
    let max_w = points
        .iter()
        .map(|(_, w)| *w as f32)
        .fold(f32::NEG_INFINITY, f32::max);
    let (lo, hi, step) = if points.is_empty() {
        axis_range(0.0, 0.0)
    } else {
        axis_range(min_w, max_w)
    };
    let y_of = |w: f32| {
        let t = ((w - lo) / (hi - lo).max(1e-3)).clamp(0.0, 1.0);
        plot.bottom() - t * plot.height()
    };
    let x_of = |ts: u64| {
        let frac = ts.saturating_sub(t_first) as f32 / t_span as f32;
        plot.left() + frac.clamp(0.0, 1.0) * plot.width()
    };

    // 横向网格线与纵轴刻度。
    let mut tick_v = lo;
    while tick_v <= hi + 0.01 {
        let y = y_of(tick_v);
        p.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, pal.grid),
        );
        p.text(
            Pos2::new(plot.left() - 9.0, y),
            Align2::RIGHT_CENTER,
            format_tick(tick_v),
            FontId::new(10.0, FontFamily::Proportional),
            pal.dim,
        );
        tick_v += step;
    }
    // 纵向网格与横轴时间刻度（四等分）。
    for i in 0..=3 {
        let f = i as f32 / 3.0;
        let x = plot.left() + f * plot.width();
        if i > 0 && i < 3 {
            p.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0, fade(pal.grid, if pal.dark { 55 } else { 70 })),
            );
        }
        let ts = t_first + (t_span as f32 * f).round() as u64;
        let label = format_clock(ts);
        let (pos, align) = if i == 0 {
            (
                Pos2::new(plot.left(), plot.bottom() + 14.0),
                Align2::LEFT_CENTER,
            )
        } else if i == 3 {
            (
                Pos2::new(plot.right(), plot.bottom() + 14.0),
                Align2::RIGHT_CENTER,
            )
        } else {
            (Pos2::new(x, plot.bottom() + 14.0), Align2::CENTER_CENTER)
        };
        p.text(
            pos,
            align,
            label,
            FontId::new(10.0, FontFamily::Proportional),
            pal.dim,
        );
    }
    // 坐标轴主线（左纵轴 + 下横轴），比网格更清晰但不抢曲线。
    let axis_stroke = Stroke::new(1.0, pal.axis);
    p.line_segment(
        [
            Pos2::new(plot.left(), plot.top()),
            Pos2::new(plot.left(), plot.bottom()),
        ],
        axis_stroke,
    );
    p.line_segment(
        [
            Pos2::new(plot.left(), plot.bottom()),
            Pos2::new(plot.right(), plot.bottom()),
        ],
        axis_stroke,
    );

    // 顶部留白 + 曲线下端淡出，形成柔和的面状渐变。
    let samples: Vec<Sample> = points
        .iter()
        .map(|&(ts, words)| Sample {
            ts,
            words,
            pos: Pos2::new(x_of(ts), y_of(words as f32)),
        })
        .collect();

    if samples.len() >= 2 {
        let raw_pts: Vec<Pos2> = samples.iter().map(|s| s.pos).collect();
        let smooth = smooth_curve(&raw_pts, 14);
        let total_segments = smooth.len().saturating_sub(1);
        let pos_f = total_segments as f32 * reveal.clamp(0.0, 1.0);
        let whole = (pos_f.floor() as usize).min(total_segments);
        let frac = pos_f - whole as f32;
        let mut visible: Vec<Pos2> = smooth[..=whole].to_vec();
        if whole < total_segments && frac > 0.001 {
            visible.push(smooth[whole].lerp(smooth[whole + 1], frac));
        }
        if visible.len() >= 2 {
            // 面积渐变（预乘 Alpha 顶点色，底边完全透明）。
            let top_col = fade(pal.accent, if pal.dark { 58 } else { 42 });
            let bottom_col = fade(pal.accent, 0);
            let mut mesh = egui::Mesh::default();
            for pt in &visible {
                mesh.colored_vertex(*pt, top_col);
                mesh.colored_vertex(Pos2::new(pt.x, plot.bottom()), bottom_col);
            }
            for i in 0..visible.len() - 1 {
                let b = (i * 2) as u32;
                mesh.add_triangle(b, b + 1, b + 2);
                mesh.add_triangle(b + 1, b + 3, b + 2);
            }
            p.with_clip_rect(plot).add(egui::Shape::mesh(mesh));

            // 柔光描边 + 主曲线，让线在深/浅主题下都更柔和。
            let glow = Stroke::new(6.5, fade(pal.accent, if pal.dark { 34 } else { 24 }));
            p.with_clip_rect(plot)
                .add(egui::Shape::line(visible.clone(), glow));
            p.with_clip_rect(plot).add(egui::Shape::line(
                visible.clone(),
                Stroke::new(2.2, pal.accent),
            ));
            if let Some(last) = visible.last() {
                p.circle_filled(*last, 6.5, fade(pal.accent, if pal.dark { 50 } else { 32 }));
                p.circle_filled(*last, 3.4, pal.accent);
            }
        }
    } else {
        // 只有初始数据时仍保留坐标轴，并给出柔和的引导提示。
        let hint = "开始写作后，这里会生成字数曲线";
        let galley = p.layout_no_wrap(
            hint.to_owned(),
            FontId::new(11.0, FontFamily::Proportional),
            pal.dim,
        );
        let size = galley.size();
        let bg = Rect::from_center_size(plot.center(), size + Vec2::new(24.0, 14.0));
        p.rect_filled(bg, 14.0, fade(pal.accent, if pal.dark { 20 } else { 12 }));
        p.galley(bg.center() - size * 0.5, galley, pal.dim);
    }

    // 悬停交互：竖向参考线 + 曲线上的强调点 + 浮动数据提示卡。
    if reveal > 0.7
        && !samples.is_empty()
        && let Some(ptr) = card_resp.hover_pos()
        && plot.expand2(Vec2::new(10.0, 4.0)).contains(ptr)
    {
        let nearest = samples
            .iter()
            .min_by(|a, b| (a.pos.x - ptr.x).abs().total_cmp(&(b.pos.x - ptr.x).abs()))
            .copied();
        if let Some(s) = nearest {
            let clip_painter = p.with_clip_rect(plot);
            let dashes = egui::Shape::dashed_line(
                &[
                    Pos2::new(s.pos.x, plot.top()),
                    Pos2::new(s.pos.x, plot.bottom()),
                ],
                Stroke::new(1.0, fade(pal.accent, if pal.dark { 110 } else { 80 })),
                4.0,
                3.0,
            );
            clip_painter.extend(dashes);
            p.circle_filled(s.pos, 8.0, fade(pal.accent, if pal.dark { 54 } else { 34 }));
            p.circle_filled(s.pos, 4.2, pal.tooltip_bg);
            p.circle_stroke(s.pos, 4.0, Stroke::new(2.0, pal.accent));

            let tip_w = 108.0;
            let tip_h = 46.0;
            let mut tx = s.pos.x + 14.0;
            if tx + tip_w > card_rect.right() - 10.0 {
                tx = s.pos.x - 14.0 - tip_w;
            }
            let ty = (s.pos.y - tip_h - 12.0)
                .clamp(card_rect.top() + 48.0, card_rect.bottom() - tip_h - 40.0);
            let tip_rect = Rect::from_min_size(Pos2::new(tx, ty), Vec2::new(tip_w, tip_h));
            p.rect_filled(tip_rect, 9.0, pal.tooltip_bg);
            p.rect_stroke(
                tip_rect,
                9.0,
                Stroke::new(1.0, pal.border),
                egui::StrokeKind::Inside,
            );
            p.text(
                Pos2::new(tip_rect.left() + 11.0, tip_rect.top() + 14.0),
                Align2::LEFT_CENTER,
                format_clock(s.ts),
                FontId::new(10.0, FontFamily::Proportional),
                pal.dim,
            );
            p.text(
                Pos2::new(tip_rect.left() + 11.0, tip_rect.top() + 31.0),
                Align2::LEFT_CENTER,
                format!("{} 字", format_thousands(s.words)),
                FontId::new(12.4, FontFamily::Proportional),
                pal.text,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_curve_keeps_endpoints_and_softens_corners() {
        let pts = vec![
            Pos2::new(0.0, 100.0),
            Pos2::new(50.0, 20.0),
            Pos2::new(100.0, 80.0),
            Pos2::new(150.0, 40.0),
        ];
        let smooth = smooth_curve(&pts, 16);
        assert!(smooth.len() > pts.len() * 4);
        assert!((smooth.first().unwrap().x - pts[0].x).abs() < 0.01);
        assert!((smooth.first().unwrap().y - pts[0].y).abs() < 0.01);
        assert!((smooth.last().unwrap().x - pts.last().unwrap().x).abs() < 0.01);
        assert!((smooth.last().unwrap().y - pts.last().unwrap().y).abs() < 0.01);
        // 曲线保持在点的 x 范围内，且单调插值不越过数据点的 y 范围。
        assert!(smooth.iter().all(|p| (0.0..=150.0).contains(&p.x)));
        assert!(smooth.iter().all(|p| (20.0..=100.0).contains(&p.y)));
    }

    #[test]
    fn axis_range_has_padding_and_nice_steps() {
        let (lo, hi, step) = axis_range(0.0, 1000.0);
        assert!(lo <= 0.0 && hi >= 1000.0);
        assert!(step > 0.0);
        let intervals = ((hi - lo) / step).round() as usize;
        assert!((3..=6).contains(&intervals));
        let (lo, hi, step) = axis_range(12.0, 12.0);
        assert!(lo < 12.0 && hi > 12.0 && step >= 1.0);
    }

    #[test]
    fn history_dedup_keeps_last_word_count_for_same_second() {
        let h = vec![(10, 100), (12, 120), (12, 130), (20, 160)];
        let d = dedup_history(&h);
        assert_eq!(d, vec![(10, 100), (12, 130), (20, 160)]);
    }

    fn run_stats_frame(
        ctx: &egui::Context,
        stats: &mut WritingStats,
        doc_stats: &crate::document::Stats,
        theme: &Theme,
        time: Option<f64>,
    ) -> (Vec<String>, bool) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
            time,
            ..Default::default()
        };
        let mut texts = Vec::new();
        let mut saw_curve = false;
        // Window 首帧只登记 Area 尺寸，第二帧才真正布局并产出可命中的形状。
        let mut warm = ctx.run_ui(input.clone(), |root| {
            stats.show(root.ctx(), doc_stats, theme);
        });
        warm.textures_delta.clear();
        let mut out = ctx.run_ui(input, |root| {
            stats.show(root.ctx(), doc_stats, theme);
        });
        out.textures_delta.clear();
        for cs in &out.shapes {
            collect_shapes(&cs.shape, &mut texts, &mut saw_curve);
        }
        (texts, saw_curve)
    }

    #[test]
    fn stats_window_paints_axes_and_curve_without_panic() {
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let doc_stats = crate::document::Stats {
            words: 240,
            chars: 300,
            cjk: 240,
            lines: 8,
            reading_min: 1,
        };
        let ctx = egui::Context::default();

        // 单点历史：仍显示标题与真实坐标轴，用引导文案代替曲线。
        let mut stats = WritingStats::new(100);
        stats.open = true;
        stats.session_start = 1_700_000_000;
        stats.history = vec![(1_700_000_000, 100)];
        let (all, _) = run_stats_frame(&ctx, &mut stats, &doc_stats, &theme, None);
        assert!(all.iter().any(|t| t == "写作统计"), "应显示新标题：{all:?}");
        assert!(
            all.iter().any(|t| t.contains("横轴时间")),
            "应显示坐标轴说明：{all:?}"
        );
        assert!(
            all.iter().any(|t| t.contains("字数变化")),
            "应显示图表标题：{all:?}"
        );
        assert!(
            all.iter().any(|t| t.contains("开始写作后")),
            "单点历史应显示引导提示：{all:?}"
        );

        // 多点历史 + 动画结束：应画出面积渐变（Mesh）与平滑曲线，并显示时间刻度。
        stats.opened_at = Some(0.0);
        stats.history = vec![
            (1_700_000_000, 100),
            (1_700_000_060, 160),
            (1_700_000_120, 140),
            (1_700_000_180, 240),
        ];
        let (all, saw_curve) = run_stats_frame(&ctx, &mut stats, &doc_stats, &theme, Some(10.0));
        assert!(saw_curve, "多点历史应画出曲线与面积渐变");
        assert!(
            all.iter().any(|t| t.contains(':') && t.len() == 5),
            "横轴应显示 HH:MM 时间刻度：{all:?}"
        );
        assert!(
            !all.iter().any(|t| t.contains("开始写作后")),
            "已有多个历史点时不应再显示空态引导：{all:?}"
        );
    }

    fn collect_shapes(shape: &egui::Shape, texts: &mut Vec<String>, saw_curve: &mut bool) {
        match shape {
            egui::Shape::Text(t) => texts.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_shapes(s, texts, saw_curve);
                }
            }
            egui::Shape::Path(_) | egui::Shape::Mesh(_) => *saw_curve = true,
            _ => {}
        }
    }
}
