//! 插入表情弹窗：1:1 对齐参考页 `markdown-toolbar.html` 的 `.emoji-pop`。
//!
//! 数据来自仓库里的 `assets/emoji-icons/emoji-data.json`（1898 个 Unicode 表情、
//! 9 个分组 + 常用推荐）；弹窗结构：头部（徽标/标题/计数/关闭）、搜索框、分类
//! 页签（常用 + 9 组，5 列两行）、虚拟化 8 列表情网格（270pt 高）、底部预览与
//! 肤色选择。支持搜索评分、最近使用、肤色变体、插入后闪光动画。

use super::MarkdApp;
use super::paint::{ToolbarPalette, lerp_color, paint_gradient_rounded};
use crate::editor;
use crate::theme::Theme;
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Stroke, Vec2};
use std::collections::HashMap;
use std::sync::OnceLock;

// ============================ 尺寸常量（对齐 CSS） ============================

const POPUP_W: f32 = 452.0;
const POPUP_H: f32 = 498.0;
const HEAD_H: f32 = 60.0; // padding 14 + 36 + 10
const SEARCH_H: f32 = 38.0;
const TABS_H: f32 = 80.0; // 10 + (29*2 + 4) + 8
const SCROLL_H: f32 = 270.0;
const GRID_COLS: usize = 8;
const CELL_H: f32 = 40.0;
const CELL_GAP: f32 = 2.0;
const GRID_PAD_X: f32 = 10.0;
const GRID_W: f32 = POPUP_W - 2.0 - 4.0 - 2.0 * GRID_PAD_X; // 426
const CELL_W: f32 = (GRID_W - (GRID_COLS - 1) as f32 * CELL_GAP) / GRID_COLS as f32;
const SEARCH_CAP: usize = 400;
const RECENT_CAP: usize = 16;

const BOUNCE: (f32, f32, f32, f32) = (0.34, 1.56, 0.64, 1.0);
const EASE_OUT: (f32, f32, f32, f32) = (0.22, 1.0, 0.36, 1.0);

// ============================ 表情数据 ============================

#[derive(Clone, serde::Deserialize)]
struct RawItem {
    emoji: String,
    label: String,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    shortcode: Option<String>,
    #[serde(default)]
    tones: Vec<String>,
}

#[derive(serde::Deserialize)]
struct RawGroup {
    id: String,
    name: String,
    icon: String,
    items: Vec<RawItem>,
}

#[derive(serde::Deserialize)]
struct RawMeta {
    total: usize,
}

#[derive(serde::Deserialize)]
struct RawData {
    meta: RawMeta,
    #[serde(rename = "hotIndexes")]
    hot_indexes: Vec<usize>,
    groups: Vec<RawGroup>,
}

struct EmojiGroup {
    id: String,
    name: String,
    icon: String,
    items: Vec<usize>,
}

struct EmojiData {
    total: usize,
    groups: Vec<EmojiGroup>,
    items: Vec<RawItem>,
    hot: Vec<usize>,
    by_norm: HashMap<String, usize>,
}

fn norm_emoji(s: &str) -> String {
    s.replace('\u{FE0F}', "")
}

impl EmojiData {
    fn load() -> Self {
        // 编译期嵌入：不依赖运行目录，桌面/测试都能直接用。
        let raw: RawData = serde_json::from_str(include_str!(
            "../../../../assets/emoji-icons/emoji-data.json"
        ))
        .expect("emoji-data.json 应能解析");
        let mut items: Vec<RawItem> = Vec::new();
        let mut groups: Vec<EmojiGroup> = Vec::new();
        let mut by_norm = HashMap::new();
        for g in raw.groups {
            let mut idxs = Vec::new();
            for it in g.items {
                let idx = items.len();
                by_norm.entry(norm_emoji(&it.emoji)).or_insert(idx);
                items.push(it);
                idxs.push(idx);
            }
            groups.push(EmojiGroup {
                id: g.id,
                name: g.name,
                icon: g.icon,
                items: idxs,
            });
        }
        let hot = raw
            .hot_indexes
            .into_iter()
            .filter(|&i| i < items.len())
            .collect();
        Self {
            total: raw.meta.total.max(items.len()),
            groups,
            items,
            hot,
            by_norm,
        }
    }

    fn glyph(&self, idx: usize, tone: u8) -> String {
        let Some(it) = self.items.get(idx) else {
            return String::new();
        };
        if tone > 0
            && let Some(t) = it.tones.get((tone - 1) as usize)
            && !t.is_empty()
        {
            return t.clone();
        }
        it.emoji.clone()
    }

    fn index_of(&self, emoji: &str) -> Option<usize> {
        self.by_norm.get(&norm_emoji(emoji)).copied()
    }
}

fn data() -> &'static EmojiData {
    static DATA: OnceLock<EmojiData> = OnceLock::new();
    DATA.get_or_init(EmojiData::load)
}

/// 搜索置顶词表（与参考页 `EMOJI_SEARCH_PIN` 一致）。
const SEARCH_PIN: &[(&str, &str)] = &[
    ("火", "🔥"),
    ("火焰", "🔥"),
    ("cat", "🐱"),
    ("猫", "🐱"),
    ("猫咪", "🐱"),
    ("猫脸", "🐱"),
    ("狗", "🐶"),
    ("狗狗", "🐶"),
    ("开心", "😀"),
    ("快乐", "😀"),
    ("笑", "😄"),
    ("微笑", "😊"),
    ("哭", "😭"),
    ("难过", "😢"),
    ("生气", "😡"),
    ("爱心", "❤️"),
    ("心", "❤️"),
    ("喜欢", "😍"),
    ("点赞", "👍"),
    ("赞", "👍"),
    ("谢谢", "🙏"),
    ("感谢", "🙏"),
    ("庆祝", "🎉"),
    ("恭喜", "🎉"),
    ("咖啡", "☕"),
    ("音乐", "🎵"),
    ("书", "📚"),
    ("读书", "📚"),
    ("电脑", "💻"),
    ("工作", "💻"),
    ("飞机", "✈️"),
    ("火箭", "🚀"),
    ("太阳", "☀️"),
    ("月亮", "🌙"),
    ("下雨", "🌧️"),
    ("花", "🌸"),
    ("玫瑰", "🌹"),
    ("蛋糕", "🎂"),
    ("生日", "🎂"),
    ("礼物", "🎁"),
    ("啤酒", "🍺"),
    ("干杯", "🍻"),
    ("运动", "⚽"),
    ("足球", "⚽"),
    ("篮球", "🏀"),
    ("手机", "📱"),
    ("邮件", "📧"),
    ("时间", "⏰"),
    ("钱", "💰"),
    ("房子", "🏠"),
    ("家", "🏠"),
    ("对勾", "✅"),
    ("完成", "✅"),
    ("成功", "🎉"),
    ("错误", "❌"),
    ("警告", "⚠️"),
];

const TONE_GLYPHS: [&str; 6] = ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"];
const TONE_NAMES: [&str; 6] = [
    "默认肤色",
    "浅肤色",
    "中浅肤色",
    "中肤色",
    "中深肤色",
    "深肤色",
];

// ============================ 弹窗状态 ============================

pub(super) struct EmojiPickerState {
    pub open: bool,
    anchor: Rect,
    tab: String,
    query: String,
    pub tone: u8,
    pub recent: Vec<String>,
    preview: Option<usize>,
    flash: Option<(usize, f64)>,
    opened_at: f64,
    closing_at: Option<f64>,
    scroll_to_top: bool,
    focus_search: bool,
    /// 关闭后是否要把键盘焦点还给编辑区（点 × / Esc / 再次点按钮时为真）。
    pub return_focus: bool,
    /// 肤色或最近使用有变化，由应用层写回配置。
    pub dirty: bool,
    last_query_for_view: String,
    last_tab_for_view: String,
}

impl Default for EmojiPickerState {
    fn default() -> Self {
        Self {
            open: false,
            anchor: Rect::NOTHING,
            tab: "hot".to_string(),
            query: String::new(),
            tone: 0,
            recent: Vec::new(),
            preview: None,
            flash: None,
            opened_at: 0.0,
            closing_at: None,
            scroll_to_top: false,
            focus_search: false,
            return_focus: false,
            dirty: false,
            last_query_for_view: String::new(),
            last_tab_for_view: String::new(),
        }
    }
}

impl EmojiPickerState {
    /// 点击工具条「表情」按钮：开着就先播关闭动画，关着就打开并回到「常用」。
    pub(super) fn toggle(&mut self, anchor: Rect, now: f64, tone: u8, recent: &[String]) {
        if self.open && self.closing_at.is_none() {
            self.start_close(now, true);
            return;
        }
        self.open = true;
        self.closing_at = None;
        self.anchor = anchor;
        self.tab = "hot".to_string();
        self.query.clear();
        self.tone = tone.min(5);
        self.recent = recent.iter().take(RECENT_CAP).cloned().collect();
        self.preview = None;
        self.flash = None;
        self.opened_at = now;
        self.scroll_to_top = true;
        self.focus_search = true;
        self.return_focus = false;
        self.last_query_for_view.clear();
        self.last_tab_for_view.clear();
    }

    fn start_close(&mut self, now: f64, return_focus: bool) {
        if !self.open || self.closing_at.is_some() {
            return;
        }
        self.closing_at = Some(now);
        self.focus_search = false;
        self.return_focus = return_focus;
    }

    pub(super) fn force_close(&mut self) {
        self.open = false;
        self.closing_at = None;
        self.flash = None;
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    fn add_recent(&mut self, idx: usize) {
        let d = data();
        let Some(it) = d.items.get(idx) else { return };
        let key = norm_emoji(&it.emoji);
        self.recent.retain(|e| norm_emoji(e) != key);
        self.recent.insert(0, it.emoji.clone());
        self.recent.truncate(RECENT_CAP);
        self.dirty = true;
    }
}

// ============================ 视图构建 ============================

enum EpRow {
    /// 分组标题（最近使用 / 常用推荐）
    Section(&'static str),
    /// 一行最多 8 个表情（全局平铺下标）
    Chunk(Vec<usize>),
}

struct EpView {
    rows: Vec<EpRow>,
    count_text: String,
    first: Option<usize>,
    empty_query: Option<String>,
}

fn chunk_rows(rows: &mut Vec<EpRow>, idxs: &[usize]) {
    for c in idxs.chunks(GRID_COLS) {
        rows.push(EpRow::Chunk(c.to_vec()));
    }
}

fn fmt_thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn search_emoji(d: &EmojiData, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let tokens: Vec<&str> = q
        .trim_matches(':')
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let joined = tokens.join(" ");
    let pinned = SEARCH_PIN
        .iter()
        .find(|(k, _)| *k == joined)
        .and_then(|(_, v)| d.index_of(v));
    let mut scored: Vec<(i32, usize)> = Vec::new();
    for (i, it) in d.items.iter().enumerate() {
        let label = it.label.to_lowercase();
        let mut hay = label.clone();
        hay.push(' ');
        hay.push_str(&it.keywords.join(" ").to_lowercase());
        if !tokens.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let short = it.shortcode.as_deref().unwrap_or("").to_lowercase();
        let mut sc = 10;
        if label == joined {
            sc = 100;
        } else if tokens.len() == 1 && format!(" {hay} ").contains(&format!(" {joined} ")) {
            sc = 80;
        } else if label.starts_with(&joined) {
            sc = 70;
        } else if short == joined {
            sc = 60;
        } else if tokens.len() == 1 && short.contains(&joined) {
            sc = 45;
        } else if label.contains(&joined) {
            sc = 35;
        }
        if pinned == Some(i) {
            sc += 200;
        }
        scored.push((sc, i));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, i)| i).collect()
}

fn build_view(d: &EmojiData, tab: &str, query: &str, recent: &[String]) -> EpView {
    let q = query.trim();
    if !q.is_empty() {
        let all = search_emoji(d, q);
        let mut seen = std::collections::HashSet::new();
        let shown: Vec<usize> = all
            .iter()
            .copied()
            .filter(|i| seen.insert(*i))
            .take(SEARCH_CAP)
            .collect();
        if shown.is_empty() {
            return EpView {
                rows: Vec::new(),
                count_text: "0 个匹配表情".to_string(),
                first: None,
                empty_query: Some(q.to_string()),
            };
        }
        let mut rows = Vec::new();
        chunk_rows(&mut rows, &shown);
        let count_text = if all.len() > SEARCH_CAP {
            format!(
                "找到 {} 个 · 显示前 {} 个",
                fmt_thousands(all.len()),
                SEARCH_CAP
            )
        } else {
            format!("找到 {} 个匹配表情", fmt_thousands(all.len()))
        };
        return EpView {
            rows,
            count_text,
            first: shown.first().copied(),
            empty_query: None,
        };
    }

    let mut rows = Vec::new();
    let mut recent_idxs: Vec<usize> = Vec::new();
    for e in recent {
        if let Some(idx) = d.index_of(e)
            && !recent_idxs.contains(&idx)
        {
            recent_idxs.push(idx);
        }
    }
    let count_text;
    let first;
    if tab == "hot" {
        let hot_rest: Vec<usize> = d
            .hot
            .iter()
            .copied()
            .filter(|i| !recent_idxs.contains(i))
            .collect();
        if !recent_idxs.is_empty() {
            rows.push(EpRow::Section("最近使用"));
            chunk_rows(&mut rows, &recent_idxs);
            rows.push(EpRow::Section("常用推荐"));
            chunk_rows(&mut rows, &hot_rest);
            count_text = format!(
                "最近 {} 个 · 常用推荐 {} 个",
                recent_idxs.len(),
                hot_rest.len()
            );
            first = recent_idxs
                .first()
                .copied()
                .or_else(|| hot_rest.first().copied());
        } else {
            chunk_rows(&mut rows, &hot_rest);
            count_text = format!("{} 个 Emoji · 点击插入到光标处", fmt_thousands(d.total));
            first = hot_rest.first().copied();
        }
    } else {
        let g = d
            .groups
            .iter()
            .find(|g| g.id == tab)
            .unwrap_or(&d.groups[0]);
        let idxs = g.items.clone();
        chunk_rows(&mut rows, &idxs);
        count_text = format!("{} · {} 个表情", g.name, idxs.len());
        first = idxs.first().copied();
    }
    EpView {
        rows,
        count_text,
        first,
        empty_query: None,
    }
}

// ============================ 绘制辅助 ============================

fn shadow_blob(painter: &egui::Painter, rect: Rect, radius: u8, blur: f32, color: Color32) {
    if color.a() == 0 {
        return;
    }
    let mut shape = egui::epaint::RectShape::filled(rect, CornerRadius::same(radius), color);
    shape.blur_width = blur;
    painter.add(egui::Shape::Rect(shape));
}

fn text_at(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
    bold: bool,
) {
    let fam = if bold {
        FontFamily::Name("markd-bold".into())
    } else {
        FontFamily::Proportional
    };
    painter.text(pos, align, text, FontId::new(size, fam), color);
}

fn mono_bold() -> FontFamily {
    FontFamily::Name("markd-code-bold".into())
}

fn ellipsis_job(text: &str, font: FontId, color: Color32, max_w: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap = egui::text::TextWrapping {
        max_width: max_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job
}

fn paint_x(
    painter: &egui::Painter,
    center: Pos2,
    half: f32,
    color: Color32,
    wide: f32,
    angle: f32,
) {
    let stroke = Stroke::new(wide, color);
    let (s, c) = angle.sin_cos();
    let rot = |p: Vec2| Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c);
    let a = center + rot(Vec2::new(-half, -half));
    let b = center + rot(Vec2::new(half, half));
    let d = center + rot(Vec2::new(-half, half));
    let e = center + rot(Vec2::new(half, -half));
    painter.line_segment([a, b], stroke);
    painter.line_segment([d, e], stroke);
}

fn paint_search_icon(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(1.6 * s.max(0.8), color);
    let c = center + Vec2::new(-2.0 * s, -2.0 * s);
    painter.circle_stroke(c, 7.0 * s, stroke);
    painter.line_segment(
        [
            center + Vec2::new(3.5 * s, 3.5 * s),
            center + Vec2::new(8.0 * s, 8.0 * s),
        ],
        stroke,
    );
}

struct EpPalette {
    card: Color32,
    border: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    primary2: Color32,
    pill: Color32,
    glow: Color32,
    line: Color32,
    foot_bg: Color32,
    dark: bool,
    shadow_big: Color32,
    shadow_mid: Color32,
    shadow_small: Color32,
    hover_shadow: Color32,
    tab_on_dark: Color32,
}

impl EpPalette {
    fn new(theme: &Theme) -> Self {
        let tp = ToolbarPalette::from_dark(theme.kind.is_dark());
        let dark = theme.kind.is_dark();
        let rgba = Color32::from_rgba_unmultiplied;
        Self {
            card: tp.card,
            border: tp.card_border,
            ink: tp.ink,
            ink_soft: tp.ink_soft,
            muted: tp.muted,
            primary: tp.primary,
            primary2: tp.primary2,
            pill: tp.pill,
            glow: tp.glow,
            line: tp.line,
            foot_bg: if dark {
                rgba(255, 255, 255, 5)
            } else {
                Color32::from_rgb(0xf8, 0xf9, 0xfd)
            },
            dark,
            shadow_big: if dark {
                rgba(0, 0, 0, 184)
            } else {
                rgba(28, 40, 100, 107)
            },
            shadow_mid: if dark {
                rgba(0, 0, 0, 128)
            } else {
                rgba(28, 40, 100, 46)
            },
            shadow_small: if dark {
                rgba(0, 0, 0, 90)
            } else {
                rgba(20, 30, 60, 15)
            },
            hover_shadow: if dark {
                rgba(0, 0, 0, 140)
            } else {
                rgba(30, 40, 100, 61)
            },
            tab_on_dark: Color32::from_rgb(0xc7, 0xcd, 0xff),
        }
    }

    /// 搜索框聚焦时的底色（参考页 `--hover-bg`）。
    fn card_bright(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0x23, 0x2b, 0x46)
        } else {
            Color32::WHITE
        }
    }
}

// ============================ 主入口 ============================

/// 绘制表情弹窗；返回被点击（或搜索框回车确认）的表情字符，由应用层插入文档。
pub(super) fn show(
    ctx: &egui::Context,
    theme: &Theme,
    st: &mut EmojiPickerState,
) -> Option<String> {
    if !st.open {
        return None;
    }
    let now = ctx.input(|i| i.time);
    if let Some(t0) = st.closing_at
        && now - t0 >= 0.18
    {
        st.force_close();
        return None;
    }

    let d = data();
    let pal = EpPalette::new(theme);
    let screen = ctx
        .input(|i| i.raw.screen_rect)
        .unwrap_or_else(|| ctx.content_rect());
    let w = POPUP_W.min(screen.width() - 24.0).max(300.0);
    let h = POPUP_H;
    let anchor = if st.anchor.is_positive() {
        st.anchor
    } else {
        Rect::from_min_size(
            Pos2::new(screen.center().x, screen.top() + 80.0),
            Vec2::new(57.0, 56.0),
        )
    };
    let center_x = anchor
        .center()
        .x
        .clamp(screen.left() + 26.0, screen.right() - 26.0);
    let left = (center_x - w * 0.5).clamp(
        screen.left() + 12.0,
        (screen.right() - w - 12.0).max(screen.left() + 12.0),
    );
    let mut top = anchor.bottom() + 12.0;
    let mut above = false;
    if top + h > screen.bottom() - 12.0 && anchor.top() - 12.0 - h > 8.0 {
        top = anchor.top() - h - 12.0;
        above = true;
    }
    let top = top.max(8.0);
    let popup = Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, h));
    // 箭头中心钉在按钮中线上，按弹窗左右各 26pt 内夹紧（与参考页 --ep-ax 一致）。
    let ax = center_x.clamp(left + 26.0, left + w - 26.0);

    // Esc 关闭：全局生效（搜索框聚焦时也在捕获阶段）。
    if st.closing_at.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.start_close(now, true);
    }
    // 点弹窗与按钮之外：关闭（不归还焦点）。
    if st.closing_at.is_none()
        && ctx.input(|i| i.pointer.any_pressed())
        && let Some(p) = ctx.input(|i| i.pointer.press_origin())
    {
        let on_button = anchor.expand(6.0).contains(p);
        if !popup.contains(p) && !on_button {
            st.start_close(now, false);
        }
    }
    let closing = st.closing_at.is_some();

    // 开关动画：opacity .18s ease；transform .26s cubic-bezier(.22,1,.36,1)
    let (opacity, scaling, dy) = if let Some(t0) = st.closing_at {
        let p = ((now - t0) / 0.18).clamp(0.0, 1.0);
        (1.0 - p, 1.0 - 0.04 * p, -8.0 * p)
    } else {
        let open_p = ((now - st.opened_at) / 0.26).clamp(0.0, 1.0);
        let e = crate::editor::cubic_bezier_ease(open_p as f32, EASE_OUT) as f64;
        let alpha = ((now - st.opened_at) / 0.18).clamp(0.0, 1.0);
        (alpha, 0.96 + 0.04 * e, -8.0 * (1.0 - e))
    };
    let opacity = opacity as f32;
    let scaling = scaling as f32;
    let dy = dy as f32;
    if closing || opacity < 1.0 || scaling < 1.0 - 1e-4 {
        ctx.request_repaint_after(std::time::Duration::from_millis(8));
    }

    // 视觉缩放 + 平移：用层变换同时作用于绘制与输入坐标。
    let layer_id = egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("markd_emoji_picker"),
    );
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

    // 视图数据
    let changed_view = st.last_query_for_view != st.query || st.last_tab_for_view != st.tab;
    if changed_view {
        st.last_query_for_view = st.query.clone();
        st.last_tab_for_view = st.tab.clone();
        st.preview = None;
        st.scroll_to_top = true;
    }
    let view = build_view(d, &st.tab, &st.query, &st.recent);
    if st.preview.is_none() {
        st.preview = view.first.or(Some(0));
    }

    let mut clicked_item: Option<usize> = None;

    egui::Area::new(egui::Id::unique("markd_emoji_picker"))
        .order(egui::Order::Foreground)
        .fixed_pos(popup.min)
        .interactable(!closing)
        .show(ctx, |ui| {
            ui.set_opacity(opacity);
            let (full, _bg_resp) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
            let mut painter = ui.painter().clone();
            painter.set_opacity(opacity);

            // ---------- 阴影 + 箭头 + 弹体 ----------
            if pal.dark {
                shadow_blob(
                    &painter,
                    full.shrink(4.0).translate(Vec2::new(0.0, 26.0)),
                    20,
                    48.0,
                    pal.shadow_big,
                );
                shadow_blob(
                    &painter,
                    full.shrink(2.0).translate(Vec2::new(0.0, 10.0)),
                    20,
                    22.0,
                    pal.shadow_mid,
                );
                shadow_blob(
                    &painter,
                    full.translate(Vec2::new(0.0, 2.0)),
                    20,
                    8.0,
                    pal.shadow_small,
                );
            } else {
                shadow_blob(
                    &painter,
                    full.shrink(6.0).translate(Vec2::new(0.0, 24.0)),
                    20,
                    46.0,
                    pal.shadow_big,
                );
                shadow_blob(
                    &painter,
                    full.shrink(2.0).translate(Vec2::new(0.0, 10.0)),
                    20,
                    20.0,
                    pal.shadow_mid,
                );
                shadow_blob(
                    &painter,
                    full.translate(Vec2::new(0.0, 2.0)),
                    20,
                    7.0,
                    pal.shadow_small,
                );
            }
            let ah = ah_half();
            let arrow_tip = if above {
                Pos2::new(ax, popup.bottom() + 1.0)
            } else {
                Pos2::new(ax, popup.top() - 1.0)
            };
            let diamond = if above {
                vec![
                    arrow_tip + Vec2::new(0.0, ah),
                    arrow_tip + Vec2::new(ah, 0.0),
                    arrow_tip + Vec2::new(0.0, -ah),
                    arrow_tip + Vec2::new(-ah, 0.0),
                ]
            } else {
                vec![
                    arrow_tip + Vec2::new(0.0, -ah),
                    arrow_tip + Vec2::new(ah, 0.0),
                    arrow_tip + Vec2::new(0.0, ah),
                    arrow_tip + Vec2::new(-ah, 0.0),
                ]
            };
            painter.add(egui::Shape::convex_polygon(
                diamond.clone(),
                pal.card,
                Stroke::NONE,
            ));
            let border_stroke = Stroke::new(1.0, pal.border);
            painter.line_segment([diamond[3], diamond[0]], border_stroke);
            painter.line_segment([diamond[0], diamond[1]], border_stroke);
            // 弹体
            painter.rect(
                full,
                CornerRadius::same(20),
                pal.card,
                border_stroke,
                egui::StrokeKind::Inside,
            );
            // 内高光（inset 0 1px 0）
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
                Stroke::new(1.0, hi),
            );
            // 抹掉箭头压住的弹体上边线，让箭头与弹体连成一体
            if above {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        arrow_tip + Vec2::new(-(ah - 1.0), 0.0),
                        arrow_tip + Vec2::new(0.0, -(ah - 1.0)),
                        arrow_tip + Vec2::new(ah - 1.0, 0.0),
                    ],
                    pal.card,
                    Stroke::NONE,
                ));
            } else {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        arrow_tip + Vec2::new(-(ah - 1.0), 0.0),
                        arrow_tip + Vec2::new(0.0, ah - 1.0),
                        arrow_tip + Vec2::new(ah - 1.0, 0.0),
                    ],
                    pal.card,
                    Stroke::NONE,
                ));
            }

            let inner = full.shrink(1.0);
            let ix = inner.left();
            let iy = inner.top();

            // ---------- 头部 ----------
            let badge = Rect::from_min_size(Pos2::new(ix + 14.0, iy + 14.0), Vec2::splat(36.0));
            shadow_blob(
                &painter,
                badge.translate(Vec2::new(0.0, 8.0)),
                12,
                18.0,
                pal.glow,
            );
            paint_gradient_rounded(&painter, badge, 12, pal.primary, pal.primary2);
            painter.line_segment(
                [
                    Pos2::new(badge.left() + 8.0, badge.top() + 1.0),
                    Pos2::new(badge.right() - 8.0, badge.top() + 1.0),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 72)),
            );
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "😀",
                FontId::proportional(20.0),
                Color32::WHITE,
            );

            let ttl_x = badge.right() + 10.0;
            text_at(
                &painter,
                Pos2::new(ttl_x, iy + 14.0 + 2.0),
                Align2::LEFT_TOP,
                "插入表情",
                14.5,
                pal.ink,
                true,
            );
            let close_rect = Rect::from_min_size(
                Pos2::new(inner.right() - 14.0 - 30.0, iy + 14.0 + 3.0),
                Vec2::splat(30.0),
            );
            {
                let count_max = (close_rect.left() - 10.0 - ttl_x).max(40.0);
                let job = ellipsis_job(
                    &view.count_text,
                    FontId::proportional(11.0),
                    pal.muted,
                    count_max,
                );
                let galley = painter.layout_job(job);
                painter.galley(Pos2::new(ttl_x, iy + 14.0 + 2.0 + 20.0), galley, pal.muted);
            }
            // 关闭按钮：悬停旋转 90° + 药丸底 + 主题色
            let close_resp = ui.interact(
                close_rect,
                ui.scope_id().with("markd_ep_close"),
                if closing {
                    egui::Sense::hover()
                } else {
                    egui::Sense::click()
                },
            );
            let close_hover = if closing {
                0.0
            } else {
                ctx.animate_bool_with_time(
                    egui::Id::unique("markd_ep_close_anim"),
                    close_resp.hovered(),
                    0.26,
                )
            };
            if close_hover > 0.001 {
                let c = egui::Color32::from_rgba_unmultiplied(
                    pal.pill.r(),
                    pal.pill.g(),
                    pal.pill.b(),
                    (pal.pill.a() as f32 * close_hover).round() as u8,
                );
                painter.rect_filled(close_rect, CornerRadius::same(9), c);
            }
            let close_color = lerp_color(pal.muted, pal.primary, close_hover);
            paint_x(
                &painter,
                close_rect.center(),
                7.0,
                close_color,
                1.8,
                std::f32::consts::FRAC_PI_2 * close_hover,
            );
            if close_resp.on_hover_text("关闭 (Esc)").clicked() && !closing {
                st.start_close(now, true);
            }

            // ---------- 搜索框 ----------
            let search = Rect::from_min_size(
                Pos2::new(ix + 14.0, iy + HEAD_H),
                Vec2::new((inner.width() - 28.0).max(10.0), SEARCH_H),
            );
            let search_id = ui.scope_id().with("markd_ep_search");
            let was_focused = ctx.memory(|m| m.has_focus(search_id));
            let focused_before = was_focused || st.focus_search;
            // 底色（先画，位于文字下层）
            painter.rect_filled(search, CornerRadius::same(12), pal.pill);
            if focused_before {
                painter.rect_filled(search, CornerRadius::same(12), pal.card_bright());
            }
            let text_rect = Rect::from_min_max(
                Pos2::new(search.left() + 35.0, search.top()),
                Pos2::new(search.right() - 58.0, search.bottom()),
            );
            let edit = egui::TextEdit::singleline(&mut st.query)
                .id(search_id)
                .frame(egui::Frame::NONE)
                .desired_width(text_rect.width())
                // 输入框填满整条搜索区，文字与光标在框内垂直居中；
                // 不再靠上下不对称的 margin 垫高度，避免光标/占位文字偏高。
                .min_size(Vec2::new(text_rect.width(), text_rect.height()))
                .margin(egui::Margin::ZERO)
                .align(egui::Align2::LEFT_CENTER)
                .font(FontId::proportional(12.5))
                .text_color(pal.ink)
                .hint_text(
                    egui::RichText::new("搜索表情：开心、爱心、cat、:fire:").color(pal.muted),
                );
            let edit_resp = ui.put(text_rect, edit);
            if st.focus_search {
                edit_resp.request_focus();
                st.focus_search = false;
            }
            let focused = edit_resp.has_focus();
            if edit_resp.changed() {
                st.preview = None;
                st.scroll_to_top = true;
            }
            let has_q = !st.query.trim().is_empty();
            // 清除按钮
            let clear_rect = Rect::from_min_size(
                Pos2::new(search.right() - 8.0 - 24.0, search.center().y - 12.0),
                Vec2::splat(24.0),
            );
            if has_q {
                let clear_resp = ui.interact(
                    clear_rect,
                    ui.scope_id().with("markd_ep_clear"),
                    if closing {
                        egui::Sense::hover()
                    } else {
                        egui::Sense::click()
                    },
                );
                let hov = ctx.animate_bool_with_time(
                    egui::Id::unique("markd_ep_clear_anim"),
                    clear_resp.hovered(),
                    0.18,
                );
                if hov > 0.001 {
                    let bg = lerp_color(Color32::TRANSPARENT, pal.card, hov);
                    painter.rect_filled(clear_rect, CornerRadius::same(7), bg);
                }
                paint_x(
                    &painter,
                    clear_rect.center(),
                    6.0,
                    lerp_color(pal.muted, pal.primary, hov),
                    1.6,
                    0.0,
                );
                if clear_resp.clicked() && !closing {
                    st.query.clear();
                    st.preview = None;
                    st.scroll_to_top = true;
                    st.focus_search = true;
                }
            }
            // 搜索图标（聚焦变主题色）
            let icon_t =
                ctx.animate_bool_with_time(egui::Id::unique("markd_ep_sic"), focused, 0.18);
            paint_search_icon(
                &painter,
                Pos2::new(search.left() + 19.5, search.center().y),
                15.0,
                lerp_color(pal.muted, pal.primary, icon_t),
            );
            // 搜索框描边（聚焦主题色 + 4px 光晕）
            if focused {
                painter.rect_stroke(
                    search.expand(2.0),
                    CornerRadius::same(14),
                    Stroke::new(4.0, pal.glow),
                    egui::StrokeKind::Inside,
                );
                painter.rect_stroke(
                    search,
                    CornerRadius::same(12),
                    Stroke::new(1.0, pal.primary),
                    egui::StrokeKind::Inside,
                );
            } else {
                painter.rect_stroke(
                    search,
                    CornerRadius::same(12),
                    Stroke::new(1.0, pal.border),
                    egui::StrokeKind::Inside,
                );
            }
            // Esc 键帽（无查询时显示）
            if !has_q {
                let galley = painter.layout_no_wrap(
                    "Esc".to_string(),
                    FontId::new(9.5, mono_bold()),
                    pal.muted,
                );
                let kw = galley.size().x + 12.0;
                let kh = 17.0;
                let krect = Rect::from_min_size(
                    Pos2::new(search.right() - 10.0 - kw, search.center().y - kh * 0.5),
                    Vec2::new(kw, kh),
                );
                painter.rect(
                    krect,
                    CornerRadius::same(6),
                    pal.card,
                    Stroke::new(1.0, pal.border),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    Pos2::new(
                        krect.center().x - galley.size().x * 0.5,
                        krect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    pal.muted,
                );
            }

            // ---------- 分类页签（常用 + 9 组，5 列 × 2 行） ----------
            let tabs_y = iy + HEAD_H + SEARCH_H + 10.0;
            let tabs_x = ix + 14.0;
            let tabs_w = inner.width() - 28.0;
            let tab_w = (tabs_w - 4.0 * 4.0) / 5.0;
            let tab_h = 29.0;
            let tab_defs: Vec<(String, String, String)> =
                std::iter::once(("hot".to_string(), "常用".to_string(), "✨".to_string()))
                    .chain(
                        d.groups
                            .iter()
                            .map(|g| (g.id.clone(), g.name.clone(), g.icon.clone())),
                    )
                    .collect();
            for (n, (id, name, icon)) in tab_defs.iter().enumerate() {
                let row = n / 5;
                let col = n % 5;
                let rect = Rect::from_min_size(
                    Pos2::new(
                        tabs_x + col as f32 * (tab_w + 4.0),
                        tabs_y + row as f32 * (tab_h + 4.0),
                    ),
                    Vec2::new(tab_w, tab_h),
                );
                let resp = ui.interact(
                    rect,
                    ui.scope_id().with(("markd_ep_tab", id.as_str())),
                    if closing {
                        egui::Sense::hover()
                    } else {
                        egui::Sense::click()
                    },
                );
                let active = st.tab == *id && st.query.trim().is_empty();
                let hover = if closing {
                    0.0
                } else {
                    ctx.animate_bool_with_time(
                        egui::Id::unique(("markd_ep_tab_h", id.as_str())),
                        resp.hovered(),
                        0.16,
                    )
                };
                if active {
                    let c0 = Color32::from_rgba_unmultiplied(
                        pal.primary.r(),
                        pal.primary.g(),
                        pal.primary.b(),
                        36,
                    );
                    let c1 = Color32::from_rgba_unmultiplied(
                        pal.primary2.r(),
                        pal.primary2.g(),
                        pal.primary2.b(),
                        28,
                    );
                    paint_gradient_rounded(&painter, rect, 9, c0, c1);
                    let ring = Color32::from_rgba_unmultiplied(
                        pal.primary.r(),
                        pal.primary.g(),
                        pal.primary.b(),
                        72,
                    );
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(9),
                        Stroke::new(1.0, ring),
                        egui::StrokeKind::Inside,
                    );
                } else if hover > 0.001 {
                    let c = egui::Color32::from_rgba_unmultiplied(
                        pal.pill.r(),
                        pal.pill.g(),
                        pal.pill.b(),
                        (pal.pill.a() as f32 * hover).round() as u8,
                    );
                    painter.rect_filled(rect, CornerRadius::same(9), c);
                }
                let tcol = if active {
                    if pal.dark {
                        pal.tab_on_dark
                    } else {
                        pal.primary
                    }
                } else {
                    lerp_color(pal.ink_soft, pal.primary, hover)
                };
                let icon_gal =
                    painter.layout_no_wrap(icon.clone(), FontId::proportional(13.5), tcol);
                let label_font = if active {
                    FontId::new(11.5, FontFamily::Name("markd-bold".into()))
                } else {
                    FontId::proportional(11.5)
                };
                let label_gal = painter.layout_no_wrap(name.clone(), label_font, tcol);
                let total_w = icon_gal.size().x + 5.0 + label_gal.size().x;
                let start_x = rect.center().x - total_w * 0.5;
                let icon_pos = Pos2::new(start_x, rect.center().y - icon_gal.size().y * 0.5);
                painter.galley(icon_pos, icon_gal.clone(), tcol);
                let label_pos = Pos2::new(
                    start_x + icon_gal.size().x + 5.0,
                    rect.center().y - label_gal.size().y * 0.5,
                );
                painter.galley(label_pos, label_gal, tcol);
                if resp.clicked() && !closing && !active {
                    st.tab = id.clone();
                    st.query.clear();
                    st.last_tab_for_view.clear();
                    st.last_query_for_view.clear();
                    st.preview = None;
                    st.scroll_to_top = true;
                }
            }

            // ---------- 表情网格（虚拟化） ----------
            let scroll_outer = Rect::from_min_size(
                Pos2::new(ix + 2.0, iy + HEAD_H + SEARCH_H + TABS_H),
                Vec2::new((inner.width() - 4.0).max(10.0), SCROLL_H),
            );
            let row_h = |r: &EpRow, first_sec: bool| -> f32 {
                match r {
                    EpRow::Section(_) => {
                        if first_sec {
                            22.0
                        } else {
                            26.0
                        }
                    }
                    EpRow::Chunk(_) => CELL_H,
                }
            };
            let mut content_h = 2.0;
            let mut first_sec = true;
            for r in &view.rows {
                let rh = row_h(r, first_sec);
                if matches!(r, EpRow::Section(_)) {
                    first_sec = false;
                }
                content_h += rh + CELL_GAP;
            }
            if !view.rows.is_empty() {
                content_h -= CELL_GAP;
            }
            content_h += 8.0;
            let total_h = content_h.max(SCROLL_H);

            // 自定义滚动条样式：细、圆角、无轨道。
            let scroll_style = {
                let mut ss = egui::style::ScrollStyle::solid();
                ss.floating = true;
                ss.bar_width = 7.0;
                ss.floating_width = 7.0;
                ss.floating_allocated_width = 0.0;
                ss.handle_min_length = 28.0;
                ss.foreground_color = false;
                ss.dormant_background_opacity = 0.0;
                ss.active_background_opacity = 0.0;
                ss.interact_background_opacity = 0.0;
                ss.dormant_handle_opacity = 1.0;
                ss.active_handle_opacity = 1.0;
                ss.interact_handle_opacity = 0.85;
                ss
            };
            let mut scroll_area = egui::ScrollArea::vertical()
                .id_salt("markd_emoji_scroll")
                .max_height(SCROLL_H)
                .min_scrolled_height(SCROLL_H)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
            if st.scroll_to_top {
                scroll_area = scroll_area.vertical_scroll_offset(0.0);
                st.scroll_to_top = false;
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_outer), |ui| {
                ui.set_clip_rect(scroll_outer.intersect(ui.clip_rect()));
                ui.style_mut().spacing.scroll = scroll_style;
                ui.style_mut().visuals.widgets.inactive.bg_fill = pal.border;
                ui.style_mut().visuals.widgets.inactive.weak_bg_fill = pal.border;
                ui.style_mut().visuals.widgets.hovered.bg_fill = pal.primary;
                ui.style_mut().visuals.widgets.active.bg_fill = pal.primary;
                ui.style_mut().visuals.widgets.inactive.corner_radius = CornerRadius::same(4);
                ui.style_mut().visuals.widgets.hovered.corner_radius = CornerRadius::same(4);
                ui.style_mut().visuals.widgets.active.corner_radius = CornerRadius::same(4);
                scroll_area.show_viewport(ui, |ui, viewport| {
                    ui.set_height(total_h);
                    let grid_painter = ui
                        .painter()
                        .with_clip_rect(scroll_outer.intersect(ui.clip_rect()));
                    let content_top = ui.max_rect().top();
                    let left0 = scroll_outer.left() + GRID_PAD_X;
                    if let Some(q) = &view.empty_query {
                        let area = Rect::from_min_size(
                            Pos2::new(scroll_outer.left(), content_top + 2.0),
                            Vec2::new(scroll_outer.width(), 244.0),
                        );
                        // 参考页 .ep-empty：纵向居中、gap 5、padding 20。
                        let cx = area.center().x;
                        let top = area.top() + 20.0;
                        let usable = area.height() - 40.0;
                        let icon_h = 36.0;
                        let title_h = 18.0;
                        let hint_lh = 11.5 * 1.7;
                        let total = icon_h + 4.0 + title_h + 5.0 + hint_lh * 2.0;
                        let y0 = top + ((usable - total) * 0.5).max(0.0);
                        grid_painter.text(
                            Pos2::new(cx, y0 + icon_h * 0.5),
                            Align2::CENTER_CENTER,
                            "🙈",
                            FontId::proportional(34.0),
                            pal.muted,
                        );
                        grid_painter.text(
                            Pos2::new(cx, y0 + icon_h + 4.0 + title_h * 0.5),
                            Align2::CENTER_CENTER,
                            format!("没有找到「{q}」"),
                            FontId::new(13.0, FontFamily::Name("markd-bold".into())),
                            pal.ink_soft,
                        );
                        let hy = y0 + icon_h + 4.0 + title_h + 5.0;
                        for (li, line) in [
                            "换个关键词试试，例如「开心」「爱心」「cat」或",
                            "「:fire:」",
                        ]
                        .iter()
                        .enumerate()
                        {
                            grid_painter.text(
                                Pos2::new(cx, hy + hint_lh * (li as f32 + 0.5)),
                                Align2::CENTER_CENTER,
                                *line,
                                FontId::proportional(11.5),
                                pal.muted,
                            );
                        }
                        return;
                    }

                    let mut y = 2.0_f32;
                    let mut first_sec = true;
                    let mut hovered_cell: Option<(usize, Rect)> = None;
                    let mut flash_cell: Option<(usize, Rect)> = None;
                    let vmin = viewport.min.y;
                    let vmax = viewport.max.y;
                    for r in &view.rows {
                        let rh = row_h(r, first_sec);
                        let ry = y;
                        let visible = ry + rh >= vmin - 2.0 && ry <= vmax + 2.0;
                        if visible {
                            let screen_y = content_top + ry;
                            match r {
                                EpRow::Section(title) => {
                                    let sec_rect = Rect::from_min_size(
                                        Pos2::new(left0, screen_y),
                                        Vec2::new(GRID_W, rh),
                                    );
                                    let text_y = sec_rect.center().y + 0.5;
                                    let mut job = egui::text::LayoutJob::default();
                                    job.append(
                                        title,
                                        0.0,
                                        egui::text::TextFormat {
                                            font_id: FontId::new(
                                                10.5,
                                                FontFamily::Name("markd-bold".into()),
                                            ),
                                            color: pal.muted,
                                            extra_letter_spacing: 0.5,
                                            ..Default::default()
                                        },
                                    );
                                    let gal = grid_painter.layout_job(job);
                                    let tx = sec_rect.left() + 7.0;
                                    let ty = text_y - gal.size().y * 0.5;
                                    let tw = gal.size().x;
                                    grid_painter.galley(Pos2::new(tx, ty), gal, pal.muted);
                                    let line_y = text_y.round();
                                    grid_painter.line_segment(
                                        [
                                            Pos2::new(tx + tw + 8.0, line_y),
                                            Pos2::new(sec_rect.right() - 7.0, line_y),
                                        ],
                                        Stroke::new(1.0, pal.line),
                                    );
                                }
                                EpRow::Chunk(idxs) => {
                                    for (col, &idx) in idxs.iter().enumerate() {
                                        let cell = Rect::from_min_size(
                                            Pos2::new(
                                                left0 + col as f32 * (CELL_W + CELL_GAP),
                                                screen_y,
                                            ),
                                            Vec2::new(CELL_W, CELL_H),
                                        );
                                        if st.flash.is_some_and(|(fi, _)| fi == idx) {
                                            flash_cell = Some((idx, cell));
                                        }
                                        let resp = ui.interact(
                                            cell,
                                            ui.scope_id().with(("markd_ep_emoji", idx)),
                                            if closing {
                                                egui::Sense::hover()
                                            } else {
                                                egui::Sense::click()
                                            },
                                        );
                                        if resp.hovered() {
                                            hovered_cell = Some((idx, cell));
                                            st.preview = Some(idx);
                                        }
                                        if resp.clicked() && !closing {
                                            clicked_item = Some(idx);
                                            st.preview = Some(idx);
                                        }
                                        if hovered_cell.as_ref().is_some_and(|(hi, _)| *hi == idx)
                                            || st.flash.is_some_and(|(fi, _)| fi == idx)
                                        {
                                            continue;
                                        }
                                        grid_painter.text(
                                            cell.center(),
                                            Align2::CENTER_CENTER,
                                            d.glyph(idx, st.tone),
                                            FontId::proportional(24.0),
                                            pal.ink,
                                        );
                                    }
                                }
                            }
                        }
                        if matches!(r, EpRow::Section(_)) {
                            first_sec = false;
                        }
                        y += rh + CELL_GAP;
                    }

                    // 悬停格：后画，盖在相邻格上（对齐 z-index:1）。
                    if let Some((idx, cell)) = hovered_cell {
                        let hover_t = ctx.animate_bool_with_time(
                            egui::Id::unique(("markd_ep_hover", idx)),
                            !closing,
                            0.16,
                        );
                        let hover_e = crate::editor::cubic_bezier_ease(hover_t, BOUNCE);
                        let scale = 1.0 + 0.17 * hover_e;
                        if hover_t > 0.001 {
                            let srect = Rect::from_center_size(cell.center(), cell.size() * scale);
                            shadow_blob(
                                &painter,
                                srect.translate(Vec2::new(0.0, 6.0)),
                                11,
                                15.0,
                                Color32::from_rgba_unmultiplied(
                                    pal.hover_shadow.r(),
                                    pal.hover_shadow.g(),
                                    pal.hover_shadow.b(),
                                    (pal.hover_shadow.a() as f32 * hover_t).round() as u8,
                                ),
                            );
                            let c = Color32::from_rgba_unmultiplied(
                                pal.pill.r(),
                                pal.pill.g(),
                                pal.pill.b(),
                                (pal.pill.a() as f32 * hover_t).round() as u8,
                            );
                            grid_painter.rect_filled(srect, CornerRadius::same(11), c);
                        }
                        grid_painter.text(
                            cell.center(),
                            Align2::CENTER_CENTER,
                            d.glyph(idx, st.tone),
                            FontId::proportional(24.0 * scale),
                            pal.ink,
                        );
                    }
                    // 闪光格：epPop 0.42s（.72 → 1.28 → 1，主色底渐隐）。
                    if let Some((idx, cell)) = flash_cell {
                        let t = st.flash.map(|(_, t0)| t0).unwrap_or(now);
                        let p = ((now - t) / 0.42).clamp(0.0, 1.0);
                        if p < 1.0 {
                            ctx.request_repaint_after(std::time::Duration::from_millis(8));
                        } else {
                            st.flash = None;
                        }
                        let seg =
                            |x: f32| crate::editor::cubic_bezier_ease(x.clamp(0.0, 1.0), BOUNCE);
                        let pf = p as f32;
                        let fs = if pf < 0.45 {
                            0.72 + (1.28 - 0.72) * seg(pf / 0.45)
                        } else {
                            1.28 + (1.0 - 1.28) * seg((pf - 0.45) / 0.55)
                        };
                        let peak = 0.16
                            * if pf < 0.45 {
                                pf / 0.45
                            } else {
                                (1.0 - (pf - 0.45) / 0.55).max(0.0)
                            };
                        let srect = Rect::from_center_size(cell.center(), cell.size() * fs);
                        if peak > 0.001 {
                            let c = Color32::from_rgba_unmultiplied(
                                pal.primary.r(),
                                pal.primary.g(),
                                pal.primary.b(),
                                (peak * 255.0).round() as u8,
                            );
                            grid_painter.rect_filled(srect, CornerRadius::same(11), c);
                        }
                        grid_painter.text(
                            cell.center(),
                            Align2::CENTER_CENTER,
                            d.glyph(idx, st.tone),
                            FontId::proportional(24.0 * fs),
                            pal.ink,
                        );
                    }
                });
            });

            // 网格鼠标离开所有表情 → 预览回到首项（参考页 resetEmojiPreview）
            let grid_hovered = ctx.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|p| scroll_outer.contains(p))
            });
            if !grid_hovered && st.preview != view.first {
                st.preview = view.first.or(Some(0));
            }

            // ---------- 底部预览 + 肤色 ----------
            let foot_top = iy + HEAD_H + SEARCH_H + TABS_H + SCROLL_H;
            let foot = Rect::from_min_max(
                Pos2::new(ix, foot_top),
                Pos2::new(inner.right(), inner.bottom()),
            );
            painter.rect_filled(
                foot,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 19,
                    se: 19,
                },
                pal.foot_bg,
            );
            painter.line_segment(
                [
                    Pos2::new(foot.left(), foot.top()),
                    Pos2::new(foot.right(), foot.top()),
                ],
                Stroke::new(1.0, pal.line),
            );

            let pv_idx = st.preview.unwrap_or(0);
            let pv_item = d.items.get(pv_idx);
            let pv_rect = Rect::from_min_size(
                Pos2::new(foot.left() + 13.0, foot.top() + 8.0),
                Vec2::splat(30.0),
            );
            painter.rect(
                pv_rect,
                CornerRadius::same(9),
                pal.pill,
                Stroke::new(1.0, pal.line),
                egui::StrokeKind::Inside,
            );
            painter.text(
                pv_rect.center(),
                Align2::CENTER_CENTER,
                d.glyph(pv_idx, st.tone),
                FontId::proportional(18.0),
                pal.ink,
            );
            let pv_tx = pv_rect.right() + 8.0;
            let pv_max_w = (foot.right() - 13.0 - 170.0 - pv_tx).clamp(40.0, 155.0);
            if let Some(it) = pv_item {
                let name = if it.label.is_empty() {
                    it.emoji.clone()
                } else {
                    it.label.clone()
                };
                let job = ellipsis_job(
                    &name,
                    FontId::new(11.5, FontFamily::Name("markd-bold".into())),
                    pal.ink,
                    pv_max_w,
                );
                let gal = painter.layout_job(job);
                painter.galley(Pos2::new(pv_tx, foot.top() + 9.0), gal, pal.ink);
                let code = match it.shortcode.as_deref() {
                    Some(s) if !s.is_empty() => format!(":{s}:"),
                    _ => "Unicode Emoji".to_string(),
                };
                let job = ellipsis_job(
                    &code,
                    FontId::new(10.0, FontFamily::Monospace),
                    pal.muted,
                    pv_max_w,
                );
                let gal = painter.layout_job(job);
                painter.galley(Pos2::new(pv_tx, foot.top() + 26.0), gal, pal.muted);
            }

            // 肤色选择：右对齐
            let btn_d = 23.0;
            let btn_gap = 2.0;
            let tone_total = 6.0 * btn_d + 5.0 * btn_gap;
            let label_gal =
                painter.layout_no_wrap("肤色".to_string(), FontId::proportional(10.0), pal.muted);
            let label_w = label_gal.size().x;
            let group_w = label_w + 4.0 + tone_total;
            let gx = foot.right() - 13.0 - group_w;
            let cy = foot.center().y;
            painter.galley(
                Pos2::new(gx, cy - label_gal.size().y * 0.5),
                label_gal,
                pal.muted,
            );
            let btns_x = gx + label_w + 4.0;
            for i in 0..6u8 {
                let rect = Rect::from_center_size(
                    Pos2::new(btns_x + i as f32 * (btn_d + btn_gap) + btn_d * 0.5, cy),
                    Vec2::splat(btn_d),
                );
                let resp = ui.interact(
                    rect,
                    ui.scope_id().with(("markd_ep_tone", i)),
                    if closing {
                        egui::Sense::hover()
                    } else {
                        egui::Sense::click()
                    },
                );
                let hov = if closing {
                    0.0
                } else {
                    ctx.animate_bool_with_time(
                        egui::Id::unique(("markd_ep_tone_h", i)),
                        resp.hovered(),
                        0.15,
                    )
                };
                let on = st.tone == i;
                if on {
                    painter.circle_filled(rect.center(), 13.2, pal.glow);
                    painter.circle_filled(rect.center(), 11.5, pal.primary.gamma_multiply(0.12));
                    painter.circle_stroke(rect.center(), 11.5, Stroke::new(1.0, pal.primary));
                } else if hov > 0.001 {
                    let c = Color32::from_rgba_unmultiplied(
                        pal.pill.r(),
                        pal.pill.g(),
                        pal.pill.b(),
                        (pal.pill.a() as f32 * hov).round() as u8,
                    );
                    painter.circle_filled(rect.center(), 10.5, c);
                }
                let bump = crate::editor::cubic_bezier_ease(hov, BOUNCE);
                let scale = 1.0 + 0.12 * bump + 0.10 * hov;
                let center = rect.center() - Vec2::new(0.0, 2.0 * hov);
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    TONE_GLYPHS[i as usize],
                    FontId::proportional(14.0 * scale),
                    pal.ink,
                );
                if resp.clicked() && !closing && st.tone != i {
                    st.tone = i;
                    st.dirty = true;
                    st.preview = view.first.or(Some(0));
                }
                let _ = TONE_NAMES[i as usize];
            }
        });

    // 搜索框 Enter：插入第一个结果（与参考页一致）
    if clicked_item.is_none()
        && !closing
        && ctx
            .memory(|m| m.has_focus(egui::Id::unique("markd_emoji_picker").with("markd_ep_search")))
        && ctx.input(|i| i.key_pressed(egui::Key::Enter))
    {
        clicked_item = view.first;
    }

    if let Some(idx) = clicked_item {
        st.add_recent(idx);
        st.flash = Some((idx, now));
        st.preview = Some(idx);
        // 与参考页一致：点选表情后搜索框保持焦点（mousedown 被阻止，输入框不失焦）。
        st.focus_search = true;
        ctx.request_repaint();
        return Some(d.glyph(idx, st.tone));
    }
    None
}

fn ah_half() -> f32 {
    6.0 * std::f32::consts::SQRT_2
}

// ============================ 应用层挂接 ============================

impl MarkdApp {
    /// 工具条「表情」按钮点击：打开 / 收起弹窗。
    pub(super) fn toggle_emoji_picker(&mut self, anchor: egui::Rect, ctx: &egui::Context) {
        if self.readonly_blocks_edit() {
            return;
        }
        let now = ctx.input(|i| i.time);
        self.emoji_picker.toggle(
            anchor,
            now,
            self.config.emoji_tone,
            &self.config.emoji_recent,
        );
        ctx.request_repaint();
    }

    /// 每帧在 CentralPanel 之后绘制表情弹窗并处理插入 / 配置持久化。
    pub(super) fn emoji_picker_overlay(&mut self, ctx: &egui::Context) {
        if self.home || !self.config.show_toolbar || self.fullscreen {
            if self.emoji_picker.is_open() {
                self.emoji_picker.force_close();
            }
            return;
        }
        if !self.emoji_picker.is_open() {
            return;
        }
        let glyph = show(ctx, &self.theme, &mut self.emoji_picker);
        if let Some(glyph) = glyph
            && !glyph.is_empty()
        {
            if self.readonly_blocks_edit() {
                self.emoji_picker.force_close();
                return;
            }
            if editor::insert_inline_tag(&mut self.doc, &mut self.editor, &glyph) {
                self.on_changed();
                self.status = format!("已插入表情 {glyph}");
            } else {
                self.status = "当前块不支持插入表情".to_string();
            }
        }
        if self.emoji_picker.dirty {
            self.config.emoji_tone = self.emoji_picker.tone.min(5);
            self.config.emoji_recent = self.emoji_picker.recent.clone();
            self.emoji_picker.dirty = false;
            self.config.save();
        }
        if self.emoji_picker.return_focus {
            self.emoji_picker.return_focus = false;
            self.editor.focus_req = Some(self.editor.active);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_data_loads_all_groups_and_total() {
        let d = data();
        assert_eq!(d.total, 1898);
        assert_eq!(d.items.len(), 1898);
        assert_eq!(d.groups.len(), 9);
        assert_eq!(d.hot.len(), 48);
    }

    #[test]
    fn search_cat_finds_cat_face_by_label_keyword_and_shortcode() {
        let d = data();
        let hits = search_emoji(d, "cat");
        assert!(!hits.is_empty());
        let has_cat_face = hits.iter().any(|&i| d.items[i].emoji == "😺");
        assert!(has_cat_face, "搜索 cat 应命中 😺");
        // 冒号写法 `:fire:` 也能搜到火焰
        let hits = search_emoji(d, ":fire:");
        assert!(hits.iter().any(|&i| d.items[i].emoji == "🔥"));
    }

    #[test]
    fn tone_variant_changes_glyph_for_toneable_item() {
        let d = data();
        let idx = d
            .items
            .iter()
            .position(|it| it.emoji == "👋")
            .expect("数据里应有 👋");
        assert!(d.glyph(idx, 0).starts_with('👋'));
        assert_ne!(d.glyph(idx, 2), d.glyph(idx, 0), "肤色 2 档应输出不同字形");
        // 不支持肤色的条目在任意档位都不变
        let plain = d.items.iter().position(|it| it.emoji == "😀").unwrap();
        assert_eq!(d.glyph(plain, 3), d.glyph(plain, 0));
    }

    #[test]
    fn search_text_and_caret_are_vertically_centered_in_box() {
        let ctx = egui::Context::default();
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let mut st = EmojiPickerState::default();
        st.open = true;
        st.opened_at = -10.0;
        st.anchor = Rect::from_min_size(Pos2::new(120.0, 60.0), Vec2::new(57.0, 56.0));
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
            time: Some(1.0),
            ..Default::default()
        };
        // Area 首帧是 sizing pass（不可见），第二帧才真正绘制。
        let mut first = ctx.run_ui(input.clone(), |_root| {
            let _ = show(&ctx, &theme, &mut st);
        });
        first.textures_delta.clear();
        let mut out = ctx.run_ui(input, |_root| {
            let _ = show(&ctx, &theme, &mut st);
        });
        fn walk(
            shape: &egui::Shape,
            rects: &mut Vec<egui::epaint::RectShape>,
            texts: &mut Vec<egui::epaint::TextShape>,
        ) {
            match shape {
                egui::Shape::Rect(r) => rects.push(r.clone()),
                egui::Shape::Text(t) => texts.push(t.clone()),
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, rects, texts);
                    }
                }
                _ => {}
            }
        }
        let mut rects = Vec::new();
        let mut texts = Vec::new();
        for cs in &out.shapes {
            walk(&cs.shape, &mut rects, &mut texts);
        }
        out.textures_delta.clear();
        let search = rects
            .iter()
            .find(|r| {
                r.rect.width() > 300.0
                    && (r.rect.height() - SEARCH_H).abs() < 1.0
                    && r.corner_radius.nw >= 12
            })
            .expect("应绘制搜索框底色");
        let hint = texts
            .iter()
            .find(|t| t.galley.text().contains("搜索表情"))
            .expect("空查询时应绘制搜索占位文字");
        let text_center = hint.pos.y + hint.galley.size().y * 0.5;
        assert!(
            (text_center - search.rect.center().y).abs() <= 1.0,
            "搜索文字应与搜索框垂直居中：search={:?}, hint_top={}, hint_h={}, center={text_center}",
            search.rect,
            hint.pos.y,
            hint.galley.size().y
        );
    }

    #[test]
    fn recent_dedups_and_caps_at_16() {
        let mut st = EmojiPickerState::default();
        let d = data();
        let idx = d.items.iter().position(|it| it.emoji == "😺").unwrap();
        st.add_recent(idx);
        st.add_recent(idx);
        assert_eq!(st.recent.len(), 1);
        for i in 0..30 {
            st.recent.insert(0, format!("x{i}"));
        }
        // add_recent 会截断到 RECENT_CAP
        st.add_recent(idx);
        assert_eq!(st.recent.len(), RECENT_CAP);
        assert!(st.recent[0] == d.items[idx].emoji);
        assert_eq!(
            st.recent
                .iter()
                .filter(|e| **e == d.items[idx].emoji)
                .count(),
            1
        );
    }
}
