//! 行内标签 `[[内容]]` 的配色、源码扫描与圆角底色绘制。
//!
//! 对齐参考页 `.md-tag` 与标签背景色弹窗：
//! - 9 个预设配色（浅色 / 深色各一套）+ 无背景 + 自定义色；
//! - 编辑态与渲染态共用同一套 `TextFormat` 标记（加粗字族 + 0.94em 字号 +
//!   0.1px 字距 + `background` 作为「这是一枚彩色标签」的识别标记），
//!   圆角底色由 `tag_bg_shapes` 按 galley 字符区间叠画在文字下层；
//! - 点击命中用 `wiki_at` 找字符下标落在哪个 `[[…]]` 标签里。

use super::*;
use crate::ast::{wiki_parts, wiki_spans};

/// 一个预设标签配色（数值与参考页 `TAG_PRESETS` 一致）。
pub struct TagPreset {
    pub id: &'static str,
    pub name: &'static str,
    /// 弹窗色块底色（`--sw`）。
    pub swatch: [u8; 3],
    pub bg: [u8; 3],
    pub ink: [u8; 3],
    /// 深色主题底色（含 alpha）。
    pub bg_dark: [u8; 4],
    pub ink_dark: [u8; 3],
}

pub const TAG_PRESETS: [TagPreset; 9] = [
    TagPreset {
        id: "violet",
        name: "紫罗兰",
        swatch: [139, 92, 246],
        bg: [237, 233, 254],
        ink: [91, 33, 182],
        bg_dark: [139, 92, 246, 61],
        ink_dark: [221, 214, 254],
    },
    TagPreset {
        id: "blue",
        name: "天蓝",
        swatch: [14, 165, 233],
        bg: [224, 242, 254],
        ink: [7, 89, 133],
        bg_dark: [56, 189, 248, 51],
        ink_dark: [186, 230, 253],
    },
    TagPreset {
        id: "teal",
        name: "青色",
        swatch: [20, 184, 166],
        bg: [204, 251, 241],
        ink: [17, 94, 89],
        bg_dark: [45, 212, 191, 51],
        ink_dark: [153, 246, 228],
    },
    TagPreset {
        id: "green",
        name: "翠绿",
        swatch: [34, 197, 94],
        bg: [220, 252, 231],
        ink: [22, 101, 52],
        bg_dark: [74, 222, 128, 51],
        ink_dark: [187, 247, 208],
    },
    TagPreset {
        id: "amber",
        name: "琥珀",
        swatch: [245, 158, 11],
        bg: [254, 243, 199],
        ink: [146, 64, 14],
        bg_dark: [251, 191, 36, 56],
        ink_dark: [253, 230, 138],
    },
    TagPreset {
        id: "orange",
        name: "橙色",
        swatch: [249, 115, 22],
        bg: [255, 237, 213],
        ink: [154, 52, 18],
        bg_dark: [251, 146, 60, 56],
        ink_dark: [254, 215, 170],
    },
    TagPreset {
        id: "rose",
        name: "玫红",
        swatch: [244, 63, 94],
        bg: [255, 228, 230],
        ink: [159, 18, 57],
        bg_dark: [251, 113, 133, 56],
        ink_dark: [254, 205, 211],
    },
    TagPreset {
        id: "pink",
        name: "樱粉",
        swatch: [236, 72, 153],
        bg: [252, 231, 243],
        ink: [157, 23, 77],
        bg_dark: [244, 114, 182, 56],
        ink_dark: [251, 207, 232],
    },
    TagPreset {
        id: "slate",
        name: "雾灰",
        swatch: [100, 116, 139],
        bg: [226, 232, 240],
        ink: [51, 65, 85],
        bg_dark: [148, 163, 184, 61],
        ink_dark: [226, 232, 240],
    },
];

pub fn preset_index(id: &str) -> Option<usize> {
    TAG_PRESETS.iter().position(|p| p.id == id)
}

pub fn preset_by_id(id: &str) -> Option<&'static TagPreset> {
    preset_index(id).map(|i| &TAG_PRESETS[i])
}

/// 自定义底色的文字色：按亮度选深色 / 白色（与参考页 `tagInk` 同公式）。
pub fn tag_ink_for(rgb: [u8; 3]) -> [u8; 3] {
    let l = (0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32) / 255.0;
    if l > 0.62 {
        [17, 24, 39]
    } else {
        [255, 255, 255]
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

    /// 写进 Markdown 源码的颜色后缀：紫罗兰是默认色，不写后缀；其余写 `|id` / `|none` / `|#rrggbb`。
    pub fn suffix(&self) -> String {
        match self {
            TagChoice::Preset(0) => String::new(),
            TagChoice::None => "|none".to_string(),
            TagChoice::Preset(i) => format!(
                "|{}",
                TAG_PRESETS.get(*i).map(|p| p.id).unwrap_or("violet")
            ),
            TagChoice::Custom(rgb) => format!("|{}", rgb_to_hex(*rgb)),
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

    /// 解析后的实际绘制配色（浅 / 深主题各自一套）。
    pub fn resolve(&self, theme: &Theme, base_color: Color32) -> TagResolved {
        let dark = theme.kind.is_dark();
        match self {
            TagChoice::None => TagResolved {
                bg: None,
                ink: base_color,
                none: true,
            },
            TagChoice::Preset(i) => {
                let p = TAG_PRESETS.get(*i).unwrap_or(&TAG_PRESETS[0]);
                let bg = if dark {
                    Color32::from_rgba_unmultiplied(
                        p.bg_dark[0],
                        p.bg_dark[1],
                        p.bg_dark[2],
                        p.bg_dark[3],
                    )
                } else {
                    Color32::from_rgb(p.bg[0], p.bg[1], p.bg[2])
                };
                let ink_rgb = if dark { p.ink_dark } else { p.ink };
                TagResolved {
                    bg: Some(bg),
                    ink: Color32::from_rgb(ink_rgb[0], ink_rgb[1], ink_rgb[2]),
                    none: false,
                }
            }
            TagChoice::Custom(rgb) => {
                let ink = tag_ink_for(*rgb);
                TagResolved {
                    bg: Some(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                    ink: Color32::from_rgb(ink[0], ink[1], ink[2]),
                    none: false,
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TagResolved {
    pub bg: Option<Color32>,
    pub ink: Color32,
    pub none: bool,
}

/// 按源码后缀解析配色。
pub fn resolve_tag_spec(theme: &Theme, spec: Option<&str>, base_color: Color32) -> TagResolved {
    TagChoice::from_spec(spec).resolve(theme, base_color)
}

/// 标签文字格式：0.94em 粗体 + 0.1px 字距；彩色标签把底色写进 `background`
/// （既是渲染态 / 编辑态的统一识别标记，也在圆角底色之下垫一层同色，无违和）。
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
            font_id: egui::FontId::new(size * 0.94, bold),
            color: base_color,
            extra_letter_spacing: 0.0,
            ..Default::default()
        }
    } else {
        // 背景色不放进 `TextFormat::background`：epaint 会把 background 画成
        // 贴在字形上的直角矩形（会从圆角胶囊左缘露出方角）。改用零宽度删除线
        // 的描边色携带背景色作为「这是彩色标签」的标记，圆角底色只由
        // `tag_bg_shapes` 统一画在文字下层。
        TextFormat {
            font_id: egui::FontId::new(size * 0.94, bold),
            color: r.ink,
            background: Color32::TRANSPARENT,
            strikethrough: Stroke::new(0.0, r.bg.unwrap_or(Color32::TRANSPARENT)),
            extra_letter_spacing: 0.1,
            ..Default::default()
        }
    }
}

/// 一枚标签在所见文本里的区间（用于点击命中 / 弹窗目标）。
#[derive(Clone, Debug, PartialEq)]
pub struct WikiRange {
    pub start: usize,
    pub end: usize,
    /// 在本块里是第几个 `[[…]]`（从 0 起），与缓冲区 `wiki_spans` 顺序一致。
    pub ordinal: usize,
    /// 源码 `[[` `]]` 中间原文（含颜色后缀）。
    pub raw: String,
    pub spec: Option<String>,
}

fn walk_wiki(
    inlines: &[Inline],
    pos: &mut usize,
    ordinal: &mut usize,
    out: &mut Vec<WikiRange>,
) {
    for inl in inlines {
        match inl {
            Inline::Text(t) | Inline::Code(t) => *pos += t.chars().count(),
            Inline::Math(t) => *pos += math_pretty(t).chars().count(),
            Inline::Strong(v)
            | Inline::Emph(v)
            | Inline::Strike(v)
            | Inline::Highlight(v)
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
                let len = content.chars().count();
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

/// 所见字符下标 `idx` 落在哪枚标签里。
pub fn wiki_at(inlines: &[Inline], idx: usize) -> Option<WikiRange> {
    wiki_ranges(inlines)
        .into_iter()
        .find(|r| idx >= r.start && idx <= r.end)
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
        let x0 = galley
            .pos_from_cursor(egui::text::CCursor::new(lo))
            .left();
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
        let rect = Rect::from_min_max(Pos2::new(x0, ty), Pos2::new(x1, by)).translate(origin.to_vec2());
        let mid = Pos2::new((x0 + x1) * 0.5, ty + (by - ty) * 0.5) + origin.to_vec2();
        out.push((rect, mid));
    }
    out
}

/// 标签的圆角底色 / 描边 / hover 阴影。颜色从 section 格式里读：
/// 零宽度删除线色非透明（携带背景色）且 `extra_letter_spacing ≥ 0.05` 的连续 section 即彩色标签。
pub fn tag_bg_shapes(
    galley: &egui::Galley,
    origin: Pos2,
    theme: &Theme,
    hover_pos: Option<Pos2>,
) -> Vec<egui::Shape> {
    let text = galley.job.text.as_str();
    let mut ranges: Vec<(usize, usize, Color32, Color32)> = Vec::new(); // (start,end,bg,ink)
    let mut pos = 0usize;
    for sec in &galley.job.sections {
        let n = text[sec.byte_range.start.0..sec.byte_range.end.0]
            .chars()
            .count();
        let f = &sec.format;
        let bg = f.strikethrough.color;
        let is_tag = f.extra_letter_spacing >= 0.05
            && f.strikethrough.width <= 0.0
            && bg != Color32::TRANSPARENT
            && n > 0;
        if is_tag {
            if let Some(last) = ranges.last_mut()
                && last.1 == pos
                && last.2 == bg
                && last.3 == f.color
            {
                last.1 = pos + n;
            } else {
                ranges.push((pos, pos + n, bg, f.color));
            }
        }
        pos += n;
    }
    if ranges.is_empty() {
        return Vec::new();
    }
    let _ = theme;
    const PAD_X: f32 = 7.0;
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
            let x0 = galley
                .pos_from_cursor(egui::text::CCursor::new(lo))
                .left();
            let x1 = galley
                .pos_from_cursor(egui::text::CCursor::new(hi))
                .left();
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
            let gap_l = prev_edge
                .map(|e| (x0 - e).max(0.0))
                .unwrap_or(PAD_X);
            let gap_r = next_edge
                .map(|e| (e - x1).max(0.0))
                .unwrap_or(PAD_X);
            // 紧贴中文标点/文字时字形间空隙可能为 0：至少给 2.5px 视觉留白
            // （不超过行左缘），否则胶囊会像贴死在字上。
            let pad_l = PAD_X.min(gap_l.max(2.5)).min(left_room);
            let pad_r = PAD_X.min(gap_r.max(2.5));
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
            let hovered = hover_pos.is_some_and(|p| rect.expand(1.0).contains(p));
            let radius = egui::CornerRadius::same(7);
            if hovered {
                let shadow = egui::epaint::Shadow {
                    offset: [0, 3],
                    blur: 9,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(
                        ink.r(),
                        ink.g(),
                        ink.b(),
                        122,
                    ),
                };
                shapes.push(egui::Shape::Rect(shadow.as_shape(rect, radius)));
            }
            shapes.push(egui::Shape::rect_filled(rect, radius, bg));
            let border_a = if hovered { 87 } else { 41 };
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
    let inner: String = chars[sp.content_start..sp.close].iter().collect();
    let (content, spec) = wiki_parts(&inner);
    Some((content.to_string(), spec.map(|s| s.to_string())))
}
