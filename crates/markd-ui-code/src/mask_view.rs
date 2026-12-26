//! 渲染态敏感信息遮蔽：几何命中、临时展开状态与绘制。
//!
//! 遮蔽不改变 `LayoutJob` 文本，只在原文 galley 上盖一层圆点胶囊：
//! 排版宽度、选区下标、复制内容都与源码完全一致；悬停或点击胶囊时
//! 直接露出底层原文，不重排、不跳高。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use egui::{Color32, CornerRadius, Galley, Pos2, Rect, Stroke, StrokeKind, Vec2};
use markd_core::code_mask::{MaskOptions, MaskSegment};
use markd_core::theme::Theme;

use crate::code_ui::CodePrefs;

/// 单个遮蔽区在源码里的字符区间与字节区间。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    /// 字符下标（与 `Galley::pos_from_cursor` / 选区下标一致）。
    pub start_char: usize,
    pub end_char: usize,
}

/// 遮蔽区唯一标识：`(块下标, 代码组标签下标, 起始字节, 结束字节)`。
pub type MaskKey = (usize, usize, usize, usize);

/// 点击展开后保持的秒数；到时自动收回。
pub const REVEAL_HOLD_SECS: f64 = 3.0;

/// 渲染帧内一个遮蔽区的屏幕命中矩形与展开状态。
#[derive(Clone, Debug)]
pub struct MaskHit {
    pub key: MaskKey,
    pub span: MaskSpan,
    /// 该区在屏幕上的逐行矩形（折行时可能多段）。
    pub rects: Vec<Rect>,
    /// 当前帧是否展开（悬停或已点击固定）。
    pub revealed: bool,
    /// 是否处于点击固定展开（未到期）。
    pub pinned: bool,
}

impl MaskHit {
    pub fn contains(&self, pos: Pos2) -> bool {
        self.rects.iter().any(|r| r.expand(1.0).contains(pos))
    }
}

struct MaskCacheEntry {
    spans: Arc<Vec<MaskSpan>>,
    tick: u64,
}

const MASK_CACHE_CAP: usize = 128;

fn mask_cache() -> &'static Mutex<HashMap<(u64, usize, bool, bool), MaskCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<(u64, usize, bool, bool), MaskCacheEntry>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn spans_from_segments(code: &str, segments: &[MaskSegment]) -> Arc<Vec<MaskSpan>> {
    if segments.is_empty() {
        return Arc::new(Vec::new());
    }
    // 一次线性扫描把字节下标换算成字符下标（避免每个区间都从头数）。
    let mut spans = Vec::with_capacity(segments.len());
    let mut char_idx = 0usize;
    let mut byte_idx = 0usize;
    for seg in segments {
        while byte_idx < seg.start {
            let ch = code[byte_idx..].chars().next().unwrap_or('\0');
            byte_idx += ch.len_utf8();
            char_idx += 1;
        }
        let start_char = char_idx;
        while byte_idx < seg.end {
            let ch = code[byte_idx..].chars().next().unwrap_or('\0');
            byte_idx += ch.len_utf8();
            char_idx += 1;
        }
        spans.push(MaskSpan {
            start_byte: seg.start,
            end_byte: seg.end,
            start_char,
            end_char: char_idx,
        });
    }
    Arc::new(spans)
}

/// 解析并缓存代码块的遮蔽区间；同一份源码每帧只算一次正则。
pub fn mask_spans(code: &str, options: MaskOptions) -> Arc<Vec<MaskSpan>> {
    if !options.enabled || code.is_empty() {
        return Arc::new(Vec::new());
    }
    let key = (
        fnv1a(code.as_bytes()),
        code.len(),
        options.enabled,
        options.auto_detect,
    );
    if let Ok(mut cache) = mask_cache().lock() {
        cache
            .values_mut()
            .for_each(|e| e.tick = e.tick.wrapping_add(1));
        if let Some(entry) = cache.get(&key) {
            let spans = entry.spans.clone();
            let tick = entry.tick;
            if let Some(e) = cache.get_mut(&key) {
                e.tick = tick;
            }
            return spans;
        }
        let spans = spans_from_segments(code, &markd_core::code_mask::analyze(code, options));
        let tick = cache
            .values()
            .map(|e| e.tick)
            .max()
            .unwrap_or(0)
            .wrapping_add(1);
        if cache.len() >= MASK_CACHE_CAP {
            if let Some(oldest) = cache.iter().min_by_key(|(_, e)| e.tick).map(|(k, _)| *k) {
                cache.remove(&oldest);
            }
        }
        cache.insert(
            key,
            MaskCacheEntry {
                spans: spans.clone(),
                tick,
            },
        );
        return spans;
    }
    spans_from_segments(code, &markd_core::code_mask::analyze(code, options))
}

/// 便利入口：从当前代码偏好与 `code` 取遮蔽区间。
pub fn spans_for(code: &str, prefs: &CodePrefs) -> Arc<Vec<MaskSpan>> {
    mask_spans(code, prefs.mask_options())
}

fn state_id() -> egui::Id {
    egui::Id::unique("markd_code_mask_reveal_state")
}

/// 读取所有点击固定展开项（`key -> 到期时间`）。
fn pinned_map(ctx: &egui::Context) -> HashMap<MaskKey, f64> {
    ctx.data(|d| d.get_temp::<HashMap<MaskKey, f64>>(state_id()))
        .unwrap_or_default()
}

fn store_pinned_map(ctx: &egui::Context, map: HashMap<MaskKey, f64>) {
    ctx.data_mut(|d| d.insert_temp(state_id(), map));
}

/// 点击切换：已固定展开则立即收起；否则展开 [`REVEAL_HOLD_SECS`] 秒后自动收回。
pub fn toggle_pin(ctx: &egui::Context, key: MaskKey, now: f64) {
    let mut map = pinned_map(ctx);
    map.retain(|_, until| *until > now);
    if map.contains_key(&key) {
        map.remove(&key);
    } else {
        map.insert(key, now + REVEAL_HOLD_SECS);
    }
    store_pinned_map(ctx, map);
    ctx.request_repaint();
}

/// 某个遮蔽区在当前时刻是否处于点击固定展开。
pub fn is_pinned(ctx: &egui::Context, key: MaskKey, now: f64) -> bool {
    pinned_map(ctx).get(&key).is_some_and(|until| *until > now)
}

/// 清掉所有已过期项；返回最近一个到期时间用于安排一次重绘。
pub fn next_expiry(ctx: &egui::Context, now: f64) -> Option<f64> {
    let mut map = pinned_map(ctx);
    let before = map.len();
    map.retain(|_, until| *until > now);
    if map.len() != before {
        store_pinned_map(ctx, map.clone());
    }
    map.values()
        .copied()
        .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
}

/// 把遮蔽区换算成屏幕矩形，并叠加悬停 / 点击固定两种临时展开态。
pub fn build_hits(
    ctx: &egui::Context,
    galley: &Galley,
    origin: Pos2,
    clip: Option<Rect>,
    block: usize,
    tab: usize,
    spans: &[MaskSpan],
) -> Vec<MaskHit> {
    if spans.is_empty() {
        return Vec::new();
    }
    let now = ctx.input(|i| i.time);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let pinned = pinned_map(ctx);
    let mut hits = Vec::with_capacity(spans.len());
    for span in spans {
        let mut rects = span_rects(galley, origin, span.start_char, span.end_char);
        if let Some(c) = clip {
            for r in &mut rects {
                *r = r.intersect(c);
            }
            rects.retain(|r| r.width() > 0.5 && r.height() > 0.5);
        }
        if rects.is_empty() {
            continue;
        }
        let key: MaskKey = (block, tab, span.start_byte, span.end_byte);
        let pinned_now = pinned.get(&key).is_some_and(|until| *until > now);
        let hovered = pointer.is_some_and(|p| rects.iter().any(|r| r.expand(1.0).contains(p)));
        hits.push(MaskHit {
            key,
            span: *span,
            rects,
            revealed: pinned_now || hovered,
            pinned: pinned_now,
        });
    }
    // 若有固定展开项，在到期时刻安排一次重绘以自动收回。
    if let Some(until) = next_expiry(ctx, now) {
        let remain = (until - now).max(0.001);
        ctx.request_repaint_after(Duration::from_secs_f64(remain));
    }
    hits
}

/// 计算字符区间 `[start_char, end_char)` 在 galley 中的逐行屏幕矩形。
fn span_rects(galley: &Galley, origin: Pos2, start_char: usize, end_char: usize) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut base = 0usize;
    for row in &galley.rows {
        let row_chars = row.glyphs.len();
        let row_start = base;
        let row_end = base + row_chars;
        if start_char < row_end && end_char > row_start {
            let mut min_x = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            for (j, g) in row.glyphs.iter().enumerate() {
                let ci = row_start + j;
                if ci >= start_char && ci < end_char {
                    let x0 = origin.x + row.pos.x + g.pos.x;
                    let x1 = x0 + g.advance_width;
                    min_x = min_x.min(x0);
                    max_x = max_x.max(x1);
                }
            }
            if max_x > min_x {
                let y0 = origin.y + row.pos.y;
                let y1 = y0 + row.size.y;
                out.push(Rect::from_min_max(
                    Pos2::new(min_x, y0),
                    Pos2::new(max_x, y1),
                ));
            }
        }
        base = row_end + usize::from(row.ends_with_newline);
        if base >= end_char {
            // 继续也可能有同一行的剩余部分？不会：base 已是下一行起点，超过 end 即可结束。
            if row_start >= end_char {
                break;
            }
        }
    }
    out
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

fn with_a(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// 绘制命中项：收起态画圆点胶囊，展开态只在文字下方画淡主题色下划线。
pub fn paint_hits(ui: &egui::Ui, theme: &Theme, hits: &[MaskHit], clip: Option<Rect>) {
    if hits.is_empty() {
        return;
    }
    let clip = clip.map_or_else(|| ui.clip_rect(), |c| c.intersect(ui.clip_rect()));
    let p = ui.painter().with_clip_rect(clip);
    paint_pills(
        &p,
        theme,
        hits.iter().map(|h| (h.rects.as_slice(), h.revealed)),
    );
}

/// 部分折叠预览用：始终收起态绘制，不注册交互（点击整卡展开）。
pub fn paint_preview(
    ui: &egui::Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    clip: Option<Rect>,
    spans: &[MaskSpan],
) {
    if spans.is_empty() {
        return;
    }
    let rects: Vec<(Vec<Rect>, bool)> = spans
        .iter()
        .map(|s| (span_rects(galley, origin, s.start_char, s.end_char), false))
        .collect();
    let clip = clip.map_or_else(|| ui.clip_rect(), |c| c.intersect(ui.clip_rect()));
    let p = ui.painter().with_clip_rect(clip);
    paint_pills(
        &p,
        theme,
        rects.iter().map(|(r, hidden)| (r.as_slice(), *hidden)),
    );
}

fn paint_pills<'a>(
    p: &egui::Painter,
    theme: &Theme,
    items: impl Iterator<Item = (&'a [Rect], bool)>,
) {
    let dark = theme.kind.is_dark();
    let accent = theme.accent;
    let bg = mix(theme.code_bg, accent, if dark { 0.20 } else { 0.10 });
    let border = mix(theme.code_bg, accent, if dark { 0.52 } else { 0.36 });
    let dot = mix(accent, theme.code_bg, if dark { 0.18 } else { 0.10 });
    for (rects, revealed) in items {
        for &r in rects {
            let r = r.expand2(Vec2::new(1.0, 0.0));
            if revealed {
                // 露出原文：只在文字下沿画一条主题色细线，提示这里被临时揭示。
                let y = r.bottom() - 1.0;
                p.hline(r.x_range(), y, Stroke::new(1.0, with_a(accent, 0.62)));
                continue;
            }
            let rr = r.shrink2(Vec2::new(0.0, 1.5));
            if rr.width() < 2.0 || rr.height() < 2.0 {
                continue;
            }
            p.rect_filled(rr, CornerRadius::same(4), bg);
            p.rect_stroke(
                rr,
                CornerRadius::same(4),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            // 圆点数量随胶囊宽度变化，但封顶避免长行变成一串密密麻麻的点。
            let dots = ((rr.width() - 8.0) / 5.5).floor() as usize;
            let dots = dots.clamp(2, 16);
            let usable = (rr.width() - 8.0).max(2.0);
            let step = if dots > 1 {
                usable / (dots - 1) as f32
            } else {
                0.0
            };
            let x0 = rr.left() + 4.0;
            let cy = rr.center().y;
            for i in 0..dots {
                p.circle_filled(Pos2::new(x0 + step * i as f32, cy), 1.25, dot);
            }
        }
    }
}

/// 找到落点命中的遮蔽区下标。
pub fn hit_index_at(hits: &[MaskHit], pos: Pos2) -> Option<usize> {
    hits.iter().position(|h| h.contains(pos))
}

/// 若 `pos` 落在某个遮蔽区上，切换其展开状态并返回 `true`。
pub fn click_hit_at(ctx: &egui::Context, hits: &[MaskHit], pos: Pos2, now: f64) -> bool {
    if let Some(i) = hit_index_at(hits, pos) {
        toggle_pin(ctx, hits[i].key, now);
        // 记下这次点击被遮蔽胶囊消费：外层「点渲染态块就激活编辑」要跳过它。
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("markd_code_mask_consumed_click"),
                (pos, now),
            )
        });
        true
    } else {
        false
    }
}

/// 本帧的 `pos` 是否刚被遮蔽胶囊的点击消费（外层块响应据此不激活编辑）。
pub fn click_consumed_at(ctx: &egui::Context, pos: Pos2, now: f64) -> bool {
    ctx.data(|d| d.get_temp::<(Pos2, f64)>(egui::Id::unique("markd_code_mask_consumed_click")))
        .is_some_and(|(p, t)| p.distance(pos) <= 1.0 && now - t <= 0.2)
}

/// 分享用静态遮蔽文本（代码转图片等）：把敏感字符替换成 `•`，保留排版字符数。
pub fn masked_text_for_sharing(code: &str, prefs: &CodePrefs) -> String {
    markd_core::code_mask::masked_display_text(code, prefs.mask_options())
}

/// 折叠摘要首行预览：先遮蔽再截断。
pub fn masked_snippet(code: &str, prefs: &CodePrefs, max_chars: usize) -> String {
    markd_core::code_mask::masked_snippet(code, prefs.mask_options(), max_chars)
}

/// 给测试 / 组件用的纯几何入口（不依赖 egui 上下文）。
pub fn span_rects_for_test(
    galley: &Galley,
    origin: Pos2,
    start_char: usize,
    end_char: usize,
) -> Vec<Rect> {
    span_rects(galley, origin, start_char, end_char)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_map_bytes_to_chars_without_split_utf8() {
        let code = "中文 API_KEY=sk-abcdefghijklmnop1234 结束";
        let spans = mask_spans(code, MaskOptions::default());
        assert_eq!(spans.len(), 1);
        let s = spans[0];
        assert_eq!(&code[s.start_byte..s.end_byte], "sk-abcdefghijklmnop1234");
        let prefix: String = code[..s.start_byte].to_string();
        assert_eq!(s.start_char, prefix.chars().count());
        assert_eq!(
            s.end_char,
            s.start_char + "sk-abcdefghijklmnop1234".chars().count()
        );
    }

    #[test]
    fn toggle_pin_expires_after_hold_seconds() {
        let ctx = egui::Context::default();
        let key: MaskKey = (0, 0, 0, 10);
        assert_eq!(next_expiry(&ctx, 10.0), None);
        toggle_pin(&ctx, key, 10.0);
        assert_eq!(next_expiry(&ctx, 10.5), Some(10.0 + REVEAL_HOLD_SECS));
        // 再次点击立即取消固定。
        toggle_pin(&ctx, key, 11.0);
        assert_eq!(next_expiry(&ctx, 11.0), None);
        // 到期后自动清除。
        toggle_pin(&ctx, key, 20.0);
        assert_eq!(next_expiry(&ctx, 20.0 + REVEAL_HOLD_SECS + 0.1), None);
    }

    #[test]
    fn span_rects_cover_exact_token_width_without_moving_layout() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        let text = "const key = sk-abcdefghijklmnop1234;";
        let mut job = egui::text::LayoutJob::simple(
            text.to_string(),
            egui::FontId::monospace(14.0),
            Color32::WHITE,
            800.0,
        );
        job.wrap.max_width = 800.0;
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let spans = mask_spans(text, MaskOptions::default());
        assert_eq!(spans.len(), 1);
        let s = spans[0];
        let rects = span_rects_for_test(&galley, Pos2::ZERO, s.start_char, s.end_char);
        assert_eq!(rects.len(), 1, "单行密钥只应产生一个胶囊矩形");
        let r = rects[0];
        let token = &text[s.start_byte..s.end_byte];
        assert!(
            r.width() >= token.chars().count() as f32 * 7.0,
            "胶囊应覆盖完整 token：{r:?}"
        );
        assert!(r.height() >= 13.0, "胶囊高度应覆盖行高：{r:?}");
        // 起点在 token 前、终点在行尾之后，不能误盖整行。
        assert!(r.left() > 0.0);
        assert!(r.right() < galley.size().x + 1.0);
    }

    #[test]
    fn disabled_mask_prefs_return_no_spans() {
        let prefs = CodePrefs {
            mask_enabled: false,
            ..CodePrefs::default()
        };
        assert!(spans_for("API_KEY=sk-abcdefghijklmnop1234", &prefs).is_empty());
    }
}
