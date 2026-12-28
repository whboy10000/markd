//! 行内井号标签 `#内容` 的配色、源码扫描与圆角底色绘制。
//!
//! 对齐参考页 `.md-tag` 与标签背景色弹窗：
//! - 9 个预设配色（浅色 / 深色 / 悬停各一套）+ 无背景 + 自定义色；
//! - 所见文本是 `#` + 内容，颜色后缀 `{violet}` 在编辑态压成透明标记；
//! - 编辑态与渲染态共用同一套 `TextFormat` 标记（加粗字族 + 0.93em 字号 +
//!   0.15px 字距 + 零宽删除线色携带背景色），圆角底色由 `tag_bg_shapes`
//!   按 galley 字符区间叠画在文字下层；
//! - 点击命中用 `wiki_at` 找字符下标落在哪枚 `#…` 标签里。

use super::*;
use crate::ast::{wiki_parts, wiki_spans};

/// 一个预设标签配色（数值与参考页 `TAG_PRESETS` 一致）。
pub struct TagPreset {
    pub id: &'static str,
    pub name: &'static str,
    /// 弹窗色块底色（`--sw`）。
    pub swatch: [u8; 3],
    pub bg: [u8; 3],
    pub bg_hover: [u8; 3],
    pub ink: [u8; 3],
    /// 深色主题底色（含 alpha）。
    pub bg_dark: [u8; 4],
    pub bg_dark_hover: [u8; 4],
    pub ink_dark: [u8; 3],
}

pub const TAG_PRESETS: [TagPreset; 9] = [
    TagPreset {
        id: "violet",
        name: "紫罗兰",
        swatch: [139, 92, 246],
        bg: [240, 235, 255],
        bg_hover: [230, 221, 255],
        ink: [90, 60, 200],
        bg_dark: [139, 92, 246, 61],
        bg_dark_hover: [139, 92, 246, 87],
        ink_dark: [229, 220, 255],
    },
    TagPreset {
        id: "blue",
        name: "雾蓝",
        swatch: [14, 165, 233],
        bg: [231, 243, 255],
        bg_hover: [217, 236, 255],
        ink: [28, 95, 168],
        bg_dark: [56, 189, 248, 51],
        bg_dark_hover: [56, 189, 248, 77],
        ink_dark: [219, 241, 255],
    },
    TagPreset {
        id: "teal",
        name: "青瓷",
        swatch: [20, 184, 166],
        bg: [228, 247, 243],
        bg_hover: [213, 241, 235],
        ink: [14, 107, 99],
        bg_dark: [45, 212, 191, 51],
        bg_dark_hover: [45, 212, 191, 77],
        ink_dark: [211, 250, 244],
    },
    TagPreset {
        id: "green",
        name: "薄荷",
        swatch: [34, 197, 94],
        bg: [232, 247, 237],
        bg_hover: [219, 242, 227],
        ink: [27, 120, 68],
        bg_dark: [74, 222, 128, 51],
        bg_dark_hover: [74, 222, 128, 77],
        ink_dark: [217, 249, 228],
    },
    TagPreset {
        id: "amber",
        name: "琥珀",
        swatch: [245, 158, 11],
        bg: [255, 244, 218],
        bg_hover: [255, 236, 189],
        ink: [138, 90, 0],
        bg_dark: [251, 191, 36, 56],
        bg_dark_hover: [251, 191, 36, 82],
        ink_dark: [255, 239, 196],
    },
    TagPreset {
        id: "orange",
        name: "杏橘",
        swatch: [249, 115, 22],
        bg: [255, 237, 225],
        bg_hover: [255, 225, 205],
        ink: [163, 74, 28],
        bg_dark: [251, 146, 60, 56],
        bg_dark_hover: [251, 146, 60, 82],
        ink_dark: [255, 227, 209],
    },
    TagPreset {
        id: "rose",
        name: "玫瑰",
        swatch: [244, 63, 94],
        bg: [255, 233, 236],
        bg_hover: [255, 219, 224],
        ink: [166, 41, 69],
        bg_dark: [251, 113, 133, 56],
        bg_dark_hover: [251, 113, 133, 82],
        ink_dark: [255, 221, 227],
    },
    TagPreset {
        id: "pink",
        name: "樱粉",
        swatch: [236, 72, 153],
        bg: [252, 234, 244],
        bg_hover: [249, 219, 238],
        ink: [160, 42, 108],
        bg_dark: [244, 114, 182, 56],
        bg_dark_hover: [244, 114, 182, 82],
        ink_dark: [255, 220, 240],
    },
    TagPreset {
        id: "slate",
        name: "雾灰",
        swatch: [100, 116, 139],
        bg: [238, 241, 246],
        bg_hover: [228, 233, 241],
        ink: [68, 84, 107],
        bg_dark: [148, 163, 184, 61],
        bg_dark_hover: [148, 163, 184, 87],
        ink_dark: [232, 237, 245],
    },
];

pub fn preset_index(id: &str) -> Option<usize> {
    TAG_PRESETS.iter().position(|p| p.id == id)
}

pub fn preset_by_id(id: &str) -> Option<&'static TagPreset> {
    preset_index(id).map(|i| &TAG_PRESETS[i])
}

/// 自定义底色的文字色：与参考页 `tagInk()` 同一算法——按 HSL 找同色系
/// 深 / 浅文字候选，要求与底色对比度 ≥ 4.5:1，再按底色亮度二选一。
pub fn tag_ink_for(rgb: [u8; 3]) -> [u8; 3] {
    fn rel_lum(rgb: [u8; 3]) -> f32 {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(rgb[0]) + 0.7152 * f(rgb[1]) + 0.0722 * f(rgb[2])
    }
    fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
        let (l1, l2) = (rel_lum(a), rel_lum(b));
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    }
    fn rgb_to_hsl(rgb: [u8; 3]) -> (f32, f32, f32) {
        let (r, g, b) = (
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        );
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let l = (mx + mn) * 0.5;
        let mut h = 0.0;
        let mut s = 0.0;
        if mx != mn {
            let d = mx - mn;
            s = if l > 0.5 {
                d / (2.0 - mx - mn)
            } else {
                d / (mx + mn)
            };
            if mx == r {
                h = (g - b) / d + if g < b { 6.0 } else { 0.0 };
            } else if mx == g {
                h = (b - r) / d + 2.0;
            } else {
                h = (r - g) / d + 4.0;
            }
            h /= 6.0;
        }
        (h, s, l)
    }
    fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
        let f = |p: f32, q: f32, mut t: f32| {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        if s == 0.0 {
            let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
            return [v, v, v];
        }
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        let to_u8 = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        [
            to_u8(f(p, q, h + 1.0 / 3.0)),
            to_u8(f(p, q, h)),
            to_u8(f(p, q, h - 1.0 / 3.0)),
        ]
    }
    let (h, s, l) = rgb_to_hsl(rgb);
    let ds = s.clamp(0.40, 0.80);
    let mut dark = None;
    let mut li = (l - 0.24).min(0.42);
    while li >= 0.05 {
        let c = hsl_to_rgb(h, ds, li);
        if contrast(c, rgb) >= 4.5 {
            dark = Some(c);
            break;
        }
        li -= 0.02;
    }
    let ls = s.clamp(0.26, 0.50);
    let mut light = None;
    let mut li2 = (l + 0.32).max(0.84);
    while li2 <= 0.98 {
        let c = hsl_to_rgb(h, ls, li2);
        if contrast(c, rgb) >= 4.5 {
            light = Some(c);
            break;
        }
        li2 += 0.02;
    }
    match (dark, light) {
        (Some(d), Some(li)) => {
            if rel_lum(rgb) > 0.18 {
                d
            } else {
                li
            }
        }
        (Some(d), None) => d,
        (None, Some(li)) => li,
        (None, None) => {
            if rel_lum(rgb) > 0.18 {
                [31, 41, 55]
            } else {
                [255, 255, 255]
            }
        }
    }
}

pub fn hex_to_rgb(hex: &str) -> Option<[u8; 3]> {
    crate::ast::parse_hex_rgb(hex)
}

pub fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// 标签背景色选择（配置里持久化为 `violet` / `none` / `custom:#rrggbb`）。
#[derive(Clone, Debug, PartialEq)]
pub enum TagChoice {
    None,
    Preset(usize),
    Custom([u8; 3]),
}

impl Default for TagChoice {
    fn default() -> Self {
        TagChoice::Preset(0)
    }
}

impl TagChoice {
    pub fn from_config(s: &str) -> Self {
        let s = s.trim();
        if s == "none" {
            return TagChoice::None;
        }
        if let Some(hex) = s.strip_prefix("custom:")
            && let Some(rgb) = hex_to_rgb(hex)
        {
            return TagChoice::Custom(rgb);
        }
        if let Some(i) = preset_index(s) {
            return TagChoice::Preset(i);
        }
        TagChoice::default()
    }

    pub fn to_config_string(&self) -> String {
        match self {
            TagChoice::None => "none".to_string(),
            TagChoice::Preset(i) => TAG_PRESETS
                .get(*i)
                .map(|p| p.id)
                .unwrap_or("violet")
                .to_string(),
            TagChoice::Custom(rgb) => format!("custom:{}", rgb_to_hex(*rgb)),
        }
    }

    /// 写进 Markdown 源码的颜色后缀：紫罗兰默认不写；其余写 `{id}` / `{none}` / `{#rrggbb}`。
    pub fn suffix(&self) -> String {
        match self {
            TagChoice::Preset(0) => String::new(),
            TagChoice::None => "{none}".to_string(),
            TagChoice::Preset(i) => {
                format!(
                    "{{{}}}",
                    TAG_PRESETS.get(*i).map(|p| p.id).unwrap_or("violet")
                )
            }
            TagChoice::Custom(rgb) => format!("{{{}}}", rgb_to_hex(*rgb)),
        }
    }

    /// 从标签源码后缀（`None` = 无后缀）读出配色；无后缀即紫罗兰。
    pub fn from_spec(spec: Option<&str>) -> Self {
        match spec {
            None => TagChoice::Preset(0),
            Some("none") => TagChoice::None,
            Some(s) if s.starts_with('#') => hex_to_rgb(s)
                .map(TagChoice::Custom)
                .unwrap_or(TagChoice::Preset(0)),
            Some(s) => preset_index(s)
                .map(TagChoice::Preset)
                .unwrap_or(TagChoice::Preset(0)),
        }
    }

    /// 弹窗底部「当前 xx」与 `title` 用的中文名。
    pub fn name(&self) -> String {
        match self {
            TagChoice::None => "无背景".to_string(),
            TagChoice::Preset(i) => TAG_PRESETS
                .get(*i)
                .map(|p| p.name.to_string())
                .unwrap_or_else(|| "紫罗兰".to_string()),
            TagChoice::Custom(rgb) => format!("自定义 {}", rgb_to_hex(*rgb)),
        }
    }

    /// 解析后的实际绘制配色（浅 / 深主题各自一套，含悬停底色）。
    pub fn resolve(&self, theme: &Theme, base_color: Color32) -> TagResolved {
        let dark = theme.kind.is_dark();
        match self {
            TagChoice::None => TagResolved {
                bg: None,
                bg_hover: None,
                ink: base_color,
                ink_rgb: rgb_of(base_color),
                none: true,
            },
            TagChoice::Preset(i) => {
                let p = TAG_PRESETS.get(*i).unwrap_or(&TAG_PRESETS[0]);
                let (bg, bg_hover) = if dark {
                    (
                        Color32::from_rgba_unmultiplied(
                            p.bg_dark[0],
                            p.bg_dark[1],
                            p.bg_dark[2],
                            p.bg_dark[3],
                        ),
                        Color32::from_rgba_unmultiplied(
                            p.bg_dark_hover[0],
                            p.bg_dark_hover[1],
                            p.bg_dark_hover[2],
                            p.bg_dark_hover[3],
                        ),
                    )
                } else {
                    (
                        Color32::from_rgb(p.bg[0], p.bg[1], p.bg[2]),
                        Color32::from_rgb(p.bg_hover[0], p.bg_hover[1], p.bg_hover[2]),
                    )
                };
                let ink_rgb = if dark { p.ink_dark } else { p.ink };
                TagResolved {
                    bg: Some(bg),
                    bg_hover: Some(bg_hover),
                    ink: Color32::from_rgb(ink_rgb[0], ink_rgb[1], ink_rgb[2]),
                    ink_rgb,
                    none: false,
                }
            }
            TagChoice::Custom(rgb) => {
                let ink = tag_ink_for(*rgb);
                let mix = |t: f32| {
                    let c = [
                        (rgb[0] as f32 * (1.0 - t) + ink[0] as f32 * t).round() as u8,
                        (rgb[1] as f32 * (1.0 - t) + ink[1] as f32 * t).round() as u8,
                        (rgb[2] as f32 * (1.0 - t) + ink[2] as f32 * t).round() as u8,
                    ];
                    if dark {
                        Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 235)
                    } else {
                        Color32::from_rgb(c[0], c[1], c[2])
                    }
                };
                TagResolved {
                    bg: Some(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                    bg_hover: Some(mix(if dark { 0.08 } else { 0.10 })),
                    ink: Color32::from_rgb(ink[0], ink[1], ink[2]),
                    ink_rgb: ink,
                    none: false,
                }
            }
        }
    }
}

fn rgb_of(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TagResolved {
    pub bg: Option<Color32>,
    pub bg_hover: Option<Color32>,
    pub ink: Color32,
    pub ink_rgb: [u8; 3],
    pub none: bool,
}

/// 按源码后缀解析配色。
pub fn resolve_tag_spec(theme: &Theme, spec: Option<&str>, base_color: Color32) -> TagResolved {
    TagChoice::from_spec(spec).resolve(theme, base_color)
}

/// 标签内容文字格式：0.93em 粗体 + 0.15px 字距；彩色标签用零宽删除线的
/// 描边色携带背景色，`tag_bg_shapes` 据此在文字下层画圆角胶囊。
/// 彩色标签的 `#` 用 `-1` 宽度标记「新胶囊开始」，内容用 `0` 表示续接，
/// 这样相邻两枚同色标签也不会合并成一个胶囊。
pub fn tag_text_format(
    theme: &Theme,
    size: f32,
    base_color: Color32,
    spec: Option<&str>,
) -> TextFormat {
    let r = resolve_tag_spec(theme, spec, base_color);
    let bold = egui::FontFamily::Name("markd-bold".into());
    if r.none {
        TextFormat {
            font_id: egui::FontId::new(size * 0.93, bold),
            color: base_color,
            extra_letter_spacing: 0.0,
            ..Default::default()
        }
    } else {
        // 背景色不放进 `TextFormat::background`：epaint 会把 background 画成
        // 贴在字形上的直角矩形（会从圆角胶囊左缘露出方角）。改用零宽度删除线
        // 的描边色携带背景色作为标记，圆角底色只由 `tag_bg_shapes` 统一画。
        TextFormat {
            font_id: egui::FontId::new(size * 0.93, bold),
            color: r.ink,
            background: Color32::TRANSPARENT,
            strikethrough: Stroke::new(0.0, r.bg.unwrap_or(Color32::TRANSPARENT)),
            extra_letter_spacing: 0.15,
            ..Default::default()
        }
    }
}

/// 标签开头的 `#` 格式：同字号粗体，透明度约 0.6（悬停时由参考页提到 0.76）；
/// 彩色标签带「胶囊开始」标记（删除线宽度 -1），其余与内容格式一致。
pub fn tag_hash_format(
    theme: &Theme,
    size: f32,
    base_color: Color32,
    spec: Option<&str>,
) -> TextFormat {
    let r = resolve_tag_spec(theme, spec, base_color);
    let bold = egui::FontFamily::Name("markd-bold".into());
    let hash_ink = if r.none {
        Color32::from_rgba_unmultiplied(base_color.r(), base_color.g(), base_color.b(), 140)
    } else {
        Color32::from_rgba_unmultiplied(r.ink.r(), r.ink.g(), r.ink.b(), 153)
    };
    if r.none {
        TextFormat {
            font_id: egui::FontId::new(size * 0.93, bold),
            color: hash_ink,
            extra_letter_spacing: 0.0,
            ..Default::default()
        }
    } else {
        TextFormat {
            font_id: egui::FontId::new(size * 0.93, bold),
            color: hash_ink,
            background: Color32::TRANSPARENT,
            strikethrough: Stroke::new(-1.0, r.bg.unwrap_or(Color32::TRANSPARENT)),
            extra_letter_spacing: 0.15,
            ..Default::default()
        }
    }
}

/// 一枚标签在所见文本里的区间（用于点击命中 / 弹窗目标）。
#[derive(Clone, Debug, PartialEq)]
pub struct WikiRange {
    pub start: usize,
    pub end: usize,
    /// 在本块里是第几个井号标签（从 0 起），与缓冲区 `wiki_spans` 顺序一致。
    pub ordinal: usize,
    /// 标签原文（含颜色后缀，不含 `#`）。
    pub raw: String,
    pub spec: Option<String>,
}

fn walk_wiki(inlines: &[Inline], pos: &mut usize, ordinal: &mut usize, out: &mut Vec<WikiRange>) {
    for inl in inlines {
        match inl {
            Inline::Text(t) | Inline::Code(t) | Inline::CodeChip { text: t, .. } => {
                *pos += t.chars().count()
            }
            Inline::Math(t) => *pos += math_pretty(t).chars().count(),
            Inline::Strong(v)
            | Inline::Emph(v)
            | Inline::Strike(v)
            | Inline::Highlight(v)
            | Inline::Sup(v)
            | Inline::Sub(v)
            | Inline::Link { label: v, .. } => walk_wiki(v, pos, ordinal, out),
            Inline::Underline { content, .. } => walk_wiki(content, pos, ordinal, out),
            Inline::Span { content, .. } => walk_wiki(content, pos, ordinal, out),
            Inline::Image { alt, url, .. } => {
                let txt = if alt.is_empty() { url } else { alt };
                *pos += format!("[图片: {}]", txt).chars().count();
            }
            Inline::Footnote(id) => *pos += format!("[{}]", id).chars().count(),
            Inline::Wiki(raw) => {
                let (content, spec) = wiki_parts(raw);
                let len = 1 + content.chars().count();
                let start = *pos;
                out.push(WikiRange {
                    start,
                    end: start + len,
                    ordinal: *ordinal,
                    raw: raw.clone(),
                    spec: spec.map(|s| s.to_string()),
                });
                *ordinal += 1;
                *pos += len;
            }
            Inline::Anchor(_) => {}
            Inline::Break => *pos += 1,
        }
    }
}

/// 收集一段行内树里所有标签在所见文本里的区间（计数口径与 `append_inline` / `plain()` 一致）。
pub fn wiki_ranges(inlines: &[Inline]) -> Vec<WikiRange> {
    let mut out = Vec::new();
    let (mut pos, mut ordinal) = (0usize, 0usize);
    walk_wiki(inlines, &mut pos, &mut ordinal, &mut out);
    out
}

/// 所见字符下标 `idx` 落在哪枚标签里（右边界 exclusive：标签末尾的光标位置
/// 属于标签后面的正文，不属于标签内部）。
pub fn wiki_at(inlines: &[Inline], idx: usize) -> Option<WikiRange> {
    wiki_ranges(inlines)
        .into_iter()
        .find(|r| idx >= r.start && idx < r.end)
}

/// 标签正文（不含左右内边距）在 galley 里的逐行矩形 + 每行正文中点。
pub fn tag_content_rows(
    galley: &egui::Galley,
    origin: Pos2,
    cs: usize,
    ce: usize,
) -> Vec<(Rect, Pos2)> {
    let mut out = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        let lo = cs.max(rs);
        let hi = ce.min(re);
        if lo >= hi {
            continue;
        }
        let x0 = galley.pos_from_cursor(egui::text::CCursor::new(lo)).left();
        let x1 = galley
            .pos_from_cursor(egui::text::CCursor::new(hi))
            .left()
            .max(x0 + 2.0);
        let mut top = f32::INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        for (gi, gl) in row.glyphs.iter().enumerate() {
            let k = rs + gi;
            if k < lo || k >= hi {
                continue;
            }
            let desc = (gl.font_height - gl.font_ascent).max(0.0);
            top = top.min(gl.pos.y - gl.font_ascent);
            bottom = bottom.max(gl.pos.y + desc);
        }
        let (ty, by) = if bottom > top {
            (top, bottom)
        } else {
            (row.pos.y, row.pos.y + row.row.size.y)
        };
        let rect =
            Rect::from_min_max(Pos2::new(x0, ty), Pos2::new(x1, by)).translate(origin.to_vec2());
        let mid = Pos2::new((x0 + x1) * 0.5, ty + (by - ty) * 0.5) + origin.to_vec2();
        out.push((rect, mid));
    }
    out
}

/// 标签的圆角底色 / 描边 / hover 阴影。颜色从 section 格式里读：
/// 零宽度删除线色非透明（携带背景色）的连续 section 即彩色标签；
/// `#` 的删除线宽度为 `-1`（新胶囊开始），正文为 `0`（续接）。
pub fn tag_bg_shapes(
    galley: &egui::Galley,
    origin: Pos2,
    theme: &Theme,
    hover_pos: Option<Pos2>,
) -> Vec<egui::Shape> {
    let text = galley.job.text.as_str();
    // 没有胶囊标签 section 时直接返回：避免每帧对整段超长文本做全文
    // `chars().count()`（普通段落的高频路径）。
    let any_tag = galley.job.sections.iter().any(|sec| {
        let bg = sec.format.strikethrough.color;
        sec.format.strikethrough.width <= 0.0 && bg != Color32::TRANSPARENT
    });
    if !any_tag {
        return Vec::new();
    }
    let mut ranges: Vec<(usize, usize, Color32, Color32)> = Vec::new(); // (start,end,bg,ink)
    let mut pos = 0usize;
    for sec in &galley.job.sections {
        let n = text[sec.byte_range.start.0..sec.byte_range.end.0]
            .chars()
            .count();
        let f = &sec.format;
        let bg = f.strikethrough.color;
        let marker = f.strikethrough.width;
        let is_tag = marker <= 0.0 && bg != Color32::TRANSPARENT && n > 0;
        if is_tag {
            if marker == 0.0
                && let Some(last) = ranges.last_mut()
                && last.1 == pos
                && last.2 == bg
            {
                last.1 = pos + n;
            } else {
                // `#` 的 ink 带 60% 透明度，这里还原出纯 ink 供描边 / 阴影使用。
                let ink = Color32::from_rgb(f.color.r(), f.color.g(), f.color.b());
                ranges.push((pos, pos + n, bg, ink));
            }
        }
        pos += n;
    }
    if ranges.is_empty() {
        return Vec::new();
    }
    let dark = theme.kind.is_dark();
    const PAD_L: f32 = 7.0;
    const PAD_R: f32 = 8.0;
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        for &(cs, ce, bg, ink) in &ranges {
            let lo = cs.max(rs);
            let hi = ce.min(re);
            if lo >= hi {
                continue;
            }
            let x0 = galley.pos_from_cursor(egui::text::CCursor::new(lo)).left();
            let x1 = galley.pos_from_cursor(egui::text::CCursor::new(hi)).left();
            // 横向内边距按到相邻非空白字形的实际空隙钳制（中文无空格时不会压到邻字），
            // 行首也不越过行左缘。
            let prev_edge = row.glyphs[..lo.saturating_sub(rs).min(row.glyphs.len())]
                .iter()
                .rev()
                .find(|g| !g.chr.is_whitespace())
                .map(|g| g.pos.x + g.advance_width);
            let next_edge = row.glyphs[hi.saturating_sub(rs).min(row.glyphs.len())..]
                .iter()
                .find(|g| !g.chr.is_whitespace())
                .map(|g| g.pos.x);
            let left_room = (x0 - row.pos.x).max(0.0);
            let gap_l = prev_edge.map(|e| (x0 - e).max(0.0)).unwrap_or(PAD_L);
            let gap_r = next_edge.map(|e| (e - x1).max(0.0)).unwrap_or(PAD_R);
            // 紧贴中文标点/文字时字形间空隙可能为 0：至少给 2px 视觉留白
            // （不超过行左缘），否则胶囊会像贴死在字上。
            let pad_l = PAD_L.min(gap_l.max(2.0)).min(left_room);
            let pad_r = PAD_R.min(gap_r.max(2.0));
            let mut top = f32::INFINITY;
            let mut bottom = f32::NEG_INFINITY;
            for (gi, gl) in row.glyphs.iter().enumerate() {
                let k = rs + gi;
                if k < lo || k >= hi {
                    continue;
                }
                let desc = (gl.font_height - gl.font_ascent).max(0.0);
                top = top.min(gl.pos.y - gl.font_ascent);
                bottom = bottom.max(gl.pos.y + desc);
            }
            let (ty, by) = if bottom > top {
                (top - 1.0, bottom + 2.0)
            } else {
                (row.pos.y + 1.0, row.pos.y + row.row.size.y - 1.0)
            };
            let rect = Rect::from_min_max(
                Pos2::new(x0 - pad_l, row.pos.y + ty),
                Pos2::new(x1.max(x0) + pad_r, row.pos.y + by),
            )
            .translate(origin.to_vec2());
            let hovered = hover_pos.is_some_and(|p| rect.expand(1.5).contains(p));
            let radius = egui::CornerRadius::same(8);
            // 悬停底色：预设取参考页的 --bg-hover；自定义色按参考页 color-mix 混 8~10% ink。
            let hover_bg = TAG_PRESETS
                .iter()
                .find_map(|p| {
                    let (a, b) = if dark {
                        (p.bg_dark, p.bg_dark_hover)
                    } else {
                        (
                            [p.bg[0], p.bg[1], p.bg[2], 255],
                            [p.bg_hover[0], p.bg_hover[1], p.bg_hover[2], 255],
                        )
                    };
                    if bg.r() == a[0] && bg.g() == a[1] && bg.b() == a[2] && bg.a() == a[3] {
                        if dark {
                            Some(Color32::from_rgba_unmultiplied(b[0], b[1], b[2], b[3]))
                        } else {
                            Some(Color32::from_rgb(b[0], b[1], b[2]))
                        }
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| {
                    let t = if dark { 0.08 } else { 0.10 };
                    let mix = |a: u8, b: u8| (a as f32 * (1.0 - t) + b as f32 * t).round() as u8;
                    Color32::from_rgba_unmultiplied(
                        mix(bg.r(), ink.r()),
                        mix(bg.g(), ink.g()),
                        mix(bg.b(), ink.b()),
                        bg.a(),
                    )
                });
            // 参考页常驻的 1px 底部投影 + hover 时的 0 4px 12px -6px ink 阴影。
            let base_shadow = egui::epaint::Shadow {
                offset: [0, 1],
                blur: 2,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 56)
                } else {
                    Color32::from_rgba_unmultiplied(25, 35, 80, 13)
                },
            };
            shapes.push(egui::Shape::Rect(base_shadow.as_shape(rect, radius)));
            if hovered {
                let shadow = egui::epaint::Shadow {
                    offset: [0, 4],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), 117),
                };
                shapes.push(egui::Shape::Rect(shadow.as_shape(rect, radius)));
            }
            shapes.push(egui::Shape::rect_filled(
                rect,
                radius,
                if hovered { hover_bg } else { bg },
            ));
            let border_a = if hovered {
                if dark { 97 } else { 66 }
            } else if dark {
                56
            } else {
                36
            };
            let border = Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), border_a);
            shapes.push(egui::Shape::rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            ));
        }
    }
    shapes
}

/// 编辑态缓冲区里第 `ordinal` 枚标签的内容与源码后缀（用于弹窗副标题 / 当前选中色）。
pub fn tag_info_in_buffer(text: &str, ordinal: usize) -> Option<(String, Option<String>)> {
    let chars: Vec<char> = text.chars().collect();
    let sp = wiki_spans(&chars).into_iter().nth(ordinal)?;
    let inner: String = chars[sp.content_start..sp.end].iter().collect();
    let (content, spec) = wiki_parts(&inner);
    Some((content.to_string(), spec.map(|s| s.to_string())))
}

// ---------------------------------------------------------------------------
// 块引用 `[[文档#目标]]` 的行内芯片样式
// ---------------------------------------------------------------------------

fn mix_rgb(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// 块引用正文色：浅色主题用主题强调色，深色主题稍提亮以保证对比度。
pub fn block_ref_ink(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        mix_rgb(theme.accent, Color32::from_rgb(0xf4, 0xf4, 0xff), 0.16)
    } else {
        mix_rgb(theme.accent, theme.text, 0.08)
    }
}

/// 部分源码模式下 `[[` / `]]` 定界符的颜色：比正文浅一档，仍保持主题色系。
pub fn block_ref_delim(theme: &Theme) -> Color32 {
    mix_rgb(
        block_ref_ink(theme),
        theme.dim,
        if theme.kind.is_dark() { 0.42 } else { 0.5 },
    )
}

fn block_ref_fill(theme: &Theme, hovered: bool) -> Color32 {
    let base = theme.bg;
    let t = if theme.kind.is_dark() {
        if hovered { 0.27 } else { 0.17 }
    } else if hovered {
        0.135
    } else {
        0.075
    };
    mix_rgb(base, theme.accent, t)
}

fn block_ref_border(theme: &Theme, hovered: bool) -> Color32 {
    let t = if theme.kind.is_dark() {
        if hovered { 0.62 } else { 0.42 }
    } else if hovered {
        0.58
    } else {
        0.32
    };
    mix_rgb(theme.bg, theme.accent, t)
}

/// 所见文本里所有块引用标签的字符区间（渲染态，按 `inline` 树的 plain 下标）。
pub fn block_ref_display_ranges(inlines: &[Inline]) -> Vec<(usize, usize)> {
    fn label_len(v: &[Inline]) -> usize {
        v.iter()
            .map(|inl| match inl {
                Inline::Text(t) | Inline::Code(t) | Inline::CodeChip { text: t, .. } => {
                    t.chars().count()
                }
                Inline::Math(t) => math_pretty(t).chars().count(),
                Inline::Strong(v)
                | Inline::Emph(v)
                | Inline::Strike(v)
                | Inline::Highlight(v)
                | Inline::Sup(v)
                | Inline::Sub(v)
                | Inline::Link { label: v, .. } => label_len(v),
                Inline::Underline { content, .. } | Inline::Span { content, .. } => {
                    label_len(content)
                }
                Inline::Image { alt, url, .. } => {
                    let txt = if alt.is_empty() { url } else { alt };
                    format!("[图片: {}]", txt).chars().count()
                }
                Inline::Footnote(id) => format!("[{}]", id).chars().count(),
                Inline::Wiki(raw) => 1 + wiki_parts(raw).0.chars().count(),
                Inline::Anchor(_) => 0,
                Inline::Break => 1,
            })
            .sum()
    }
    fn walk(inlines: &[Inline], pos: &mut usize, out: &mut Vec<(usize, usize)>) {
        for inl in inlines {
            match inl {
                Inline::Link { label, url } if url.starts_with("markd-blockref://") => {
                    let len = label_len(label);
                    let start = *pos;
                    out.push((start, start + len));
                    *pos += len;
                }
                Inline::Text(t) | Inline::Code(t) | Inline::CodeChip { text: t, .. } => {
                    *pos += t.chars().count()
                }
                Inline::Math(t) => *pos += math_pretty(t).chars().count(),
                Inline::Strong(v)
                | Inline::Emph(v)
                | Inline::Strike(v)
                | Inline::Highlight(v)
                | Inline::Sup(v)
                | Inline::Sub(v)
                | Inline::Link { label: v, .. } => walk(v, pos, out),
                Inline::Underline { content, .. } | Inline::Span { content, .. } => {
                    walk(content, pos, out)
                }
                Inline::Image { alt, url, .. } => {
                    let txt = if alt.is_empty() { url } else { alt };
                    *pos += format!("[图片: {}]", txt).chars().count();
                }
                Inline::Footnote(id) => *pos += format!("[{}]", id).chars().count(),
                Inline::Wiki(raw) => *pos += 1 + wiki_parts(raw).0.chars().count(),
                Inline::Anchor(_) => {}
                Inline::Break => *pos += 1,
            }
        }
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    walk(inlines, &mut pos, &mut out);
    out
}

/// 给编辑态源码里的 `[[...]]` 块引用画圆角芯片底（底层，文字绘制在其上）。
pub fn block_ref_bg_shapes_from_source(
    galley: &egui::Galley,
    origin: Pos2,
    theme: &Theme,
    hover_pos: Option<Pos2>,
) -> Vec<egui::Shape> {
    let text = galley.job.text.as_str();
    if !text.contains("[[") {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let ranges: Vec<(usize, usize)> = crate::ast::block_ref_spans(&chars)
        .into_iter()
        .map(|sp| (sp.open, sp.end))
        .collect();
    block_ref_bg_shapes(galley, origin, theme, &ranges, hover_pos)
}

/// 给渲染态行内树里的块引用标签画圆角芯片底（底层，文字绘制在其上）。
pub fn block_ref_bg_shapes_from_inlines(
    galley: &egui::Galley,
    origin: Pos2,
    theme: &Theme,
    inlines: &[Inline],
    hover_pos: Option<Pos2>,
) -> Vec<egui::Shape> {
    let ranges = block_ref_display_ranges(inlines);
    block_ref_bg_shapes(galley, origin, theme, &ranges, hover_pos)
}

/// 块引用芯片底：圆角、淡强调色填充 + 同色系 1px 描边，纵向以字形中心对齐，
/// 高度限制在行框内，不再用 `TextFormat.background` 的直角色块。
pub fn block_ref_bg_shapes(
    galley: &egui::Galley,
    origin: Pos2,
    theme: &Theme,
    ranges: &[(usize, usize)],
    hover_pos: Option<Pos2>,
) -> Vec<egui::Shape> {
    if ranges.is_empty() {
        return Vec::new();
    }
    const PAD_L: f32 = 6.0;
    const PAD_R: f32 = 6.5;
    let radius = egui::CornerRadius::same(7);
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        for &(cs, ce) in ranges {
            let lo = cs.max(rs);
            let hi = ce.min(re);
            if lo >= hi {
                continue;
            }
            let x0 = galley.pos_from_cursor(egui::text::CCursor::new(lo)).left();
            let x1 = galley.pos_from_cursor(egui::text::CCursor::new(hi)).left();
            let prev_edge = row.glyphs[..lo.saturating_sub(rs).min(row.glyphs.len())]
                .iter()
                .rev()
                .find(|g| !g.chr.is_whitespace())
                .map(|g| g.pos.x + g.advance_width);
            let next_edge = row.glyphs[hi.saturating_sub(rs).min(row.glyphs.len())..]
                .iter()
                .find(|g| !g.chr.is_whitespace())
                .map(|g| g.pos.x);
            let gap_l = prev_edge.map(|e| (x0 - e).max(0.0)).unwrap_or(PAD_L);
            let gap_r = next_edge.map(|e| (e - x1).max(0.0)).unwrap_or(PAD_R);
            let pad_l = PAD_L.min(gap_l.max(2.0));
            let pad_r = PAD_R.min(gap_r.max(2.0));

            // 只按可见字形算纵向范围：隐藏的 `[[` / `]]` 是 0.1px 透明字，
            // 不能把芯片高度带成一条细线；再以字形中心上下对称扩展 2px。
            let mut top = f32::INFINITY;
            let mut bottom = f32::NEG_INFINITY;
            for (gi, gl) in row.glyphs.iter().enumerate() {
                let k = rs + gi;
                if k < lo || k >= hi || gl.font_height < 1.5 {
                    continue;
                }
                let desc = (gl.font_height - gl.font_ascent).max(0.0);
                top = top.min(gl.pos.y - gl.font_ascent);
                bottom = bottom.max(gl.pos.y + desc);
            }
            let glyph_mid = if bottom > top {
                (top + bottom) * 0.5
            } else {
                row.pos.y + row.row.size.y * 0.5
            };
            let glyph_h = if bottom > top {
                bottom - top
            } else {
                row.row.size.y
            };
            let h = (glyph_h + 4.0)
                .min((row.row.size.y - 1.0).max(12.0))
                .max(12.0);
            let row_top = row.pos.y + 0.5;
            let row_bottom = row.pos.y + row.row.size.y - 0.5;
            let rect_top =
                (row.pos.y + glyph_mid - h * 0.5).clamp(row_top, (row_bottom - h).max(row_top));
            let rect = Rect::from_min_max(
                Pos2::new(x0 - pad_l, rect_top),
                Pos2::new(x1.max(x0) + pad_r, rect_top + h),
            )
            .translate(origin.to_vec2());
            let hovered = hover_pos.is_some_and(|p| rect.expand(1.5).contains(p));
            shapes.push(egui::Shape::rect_filled(
                rect,
                radius,
                block_ref_fill(theme, hovered),
            ));
            shapes.push(egui::Shape::rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, block_ref_border(theme, hovered)),
                egui::StrokeKind::Inside,
            ));
        }
    }
    shapes
}
