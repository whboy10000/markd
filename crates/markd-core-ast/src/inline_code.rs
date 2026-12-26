//! 行内代码芯片（`<code class="ic-chip" …>`）的样式模型。
//!
//! 参考网页 `markdown-toolbar.html` 的「插入行内代码」轻弹窗：
//! - 预设样式直接写在 `data-ic-preset`（default / soft / pill / outline / accent / terminal）；
//! - 自定义样式沿用网页的 CSS 变量写法（`--ic-fg`、`--ic-bg`、`--ic-bd-style`、`--ic-r`、`--ic-fw` …），
//!   这样从网页复制过来的 `<code class="ic-chip" style="…">` 也能原样识别。
//!
//! 这里只保存语义化数据（颜色字符串、圆角、边框、字重），具体主题配色与布局在渲染层解析。

use serde::{Deserialize, Serialize};

/// 预设样式标识（与参考网页 `IC_PRESETS` 的 id 一一对应）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InlineCodePreset {
    Default,
    Soft,
    Pill,
    Outline,
    Accent,
    Terminal,
}

impl Default for InlineCodePreset {
    fn default() -> Self {
        Self::Default
    }
}

impl InlineCodePreset {
    pub const ALL: [InlineCodePreset; 6] = [
        InlineCodePreset::Default,
        InlineCodePreset::Soft,
        InlineCodePreset::Pill,
        InlineCodePreset::Outline,
        InlineCodePreset::Accent,
        InlineCodePreset::Terminal,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Soft => "soft",
            Self::Pill => "pill",
            Self::Outline => "outline",
            Self::Accent => "accent",
            Self::Terminal => "terminal",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "默认",
            Self::Soft => "柔和",
            Self::Pill => "胶囊",
            Self::Outline => "描边",
            Self::Accent => "强调",
            Self::Terminal => "终端",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Self::Default => "跟随主题的基础行内代码样式",
            Self::Soft => "淡紫底色、弱化边框，适合日常笔记",
            Self::Pill => "大圆角胶囊，适合术语与标签",
            Self::Outline => "透明底 + 细边框，干净克制",
            Self::Accent => "紫蓝渐变重点样式，适合关键结论",
            Self::Terminal => "深色终端风格，适合命令与路径",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id.trim().to_ascii_lowercase().as_str() {
            "default" => Self::Default,
            "soft" => Self::Soft,
            "pill" => Self::Pill,
            "outline" => Self::Outline,
            "accent" => Self::Accent,
            "terminal" => Self::Terminal,
            _ => return None,
        })
    }

    /// 参考网页 `IC_PRESETS[].seed` 对应的自定义草稿。
    pub fn seed(self) -> InlineCodeCustom {
        match self {
            Self::Default => InlineCodeCustom {
                fg: "#db2777".into(),
                bg: "#f4f6fc".into(),
                border: InlineCodeBorder::Solid,
                radius: 6,
                bold: false,
            },
            Self::Soft => InlineCodeCustom {
                fg: "#4f46e5".into(),
                bg: "#eef2ff".into(),
                border: InlineCodeBorder::None,
                radius: 7,
                bold: false,
            },
            Self::Pill => InlineCodeCustom {
                fg: "#4338ca".into(),
                bg: "#e8e9ff".into(),
                border: InlineCodeBorder::Solid,
                radius: 999,
                bold: false,
            },
            Self::Outline => InlineCodeCustom {
                fg: "#334155".into(),
                bg: "#ffffff".into(),
                border: InlineCodeBorder::Solid,
                radius: 6,
                bold: false,
            },
            Self::Accent => InlineCodeCustom {
                fg: "#ffffff".into(),
                bg: "#6366f1".into(),
                border: InlineCodeBorder::None,
                radius: 7,
                bold: true,
            },
            Self::Terminal => InlineCodeCustom {
                fg: "#a7f3d0".into(),
                bg: "#0f172a".into(),
                border: InlineCodeBorder::Solid,
                radius: 5,
                bold: false,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InlineCodeBorder {
    None,
    Solid,
    Dashed,
}

impl Default for InlineCodeBorder {
    fn default() -> Self {
        Self::Solid
    }
}

impl InlineCodeBorder {
    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Solid => "solid",
            Self::Dashed => "dashed",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "无边框",
            Self::Solid => "实线",
            Self::Dashed => "虚线",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id.trim().to_ascii_lowercase().as_str() {
            "none" => Self::None,
            "solid" => Self::Solid,
            "dashed" => Self::Dashed,
            _ => return None,
        })
    }
}

/// 自定义样式：与网页 `icSanitizeCustom` 同字段。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InlineCodeCustom {
    /// 文字颜色，规整为 `#rrggbb`。
    pub fg: String,
    /// 背景色：`transparent` 或 `#rrggbb`。
    pub bg: String,
    pub border: InlineCodeBorder,
    /// 圆角（px）：4 / 7 / 12 / 999（胶囊）。
    pub radius: u16,
    pub bold: bool,
}

impl Default for InlineCodeCustom {
    fn default() -> Self {
        Self {
            fg: "#db2777".into(),
            bg: "#eef2ff".into(),
            border: InlineCodeBorder::Solid,
            radius: 7,
            bold: false,
        }
    }
}

impl InlineCodeCustom {
    /// 清洗非法输入，口径对齐网页 `icSanitizeCustom`。
    pub fn sanitized(mut self) -> Self {
        self.fg = normalize_hex(&self.fg).unwrap_or_else(|| "#db2777".into());
        let bg_trim = self.bg.trim();
        self.bg = if bg_trim.eq_ignore_ascii_case("transparent") {
            "transparent".into()
        } else {
            normalize_hex(bg_trim).unwrap_or_else(|| "#eef2ff".into())
        };
        if !matches!(self.radius, 4 | 7 | 12 | 999) {
            self.radius = 7;
        }
        self
    }

    /// 与网页 `icCustomVars` 相同的 CSS 变量串（写进 `<code style="…">`）。
    pub fn to_css_vars(&self) -> String {
        let c = self.clone().sanitized();
        let (border_style, bw, r, px, py) = if c.radius >= 999 {
            ("solid", "1px", "999px", "10px", "2px")
        } else {
            ("solid", "1px", "6", "6px", "1.5px")
        };
        let r = if c.radius >= 999 {
            r.to_string()
        } else {
            format!("{}px", c.radius)
        };
        let bd = match c.border {
            InlineCodeBorder::None => "none".to_string(),
            other => {
                let bstyle = match other {
                    InlineCodeBorder::Dashed => "dashed",
                    _ => border_style,
                };
                return format!(
                    "--ic-fg:{};--ic-bg:{};--ic-bd:color-mix(in srgb, {} 36%, transparent);--ic-bd-style:{};--ic-bw:{};--ic-r:{};--ic-px:{};--ic-py:{};--ic-fw:{};--ic-shadow:none",
                    c.fg,
                    c.bg,
                    c.fg,
                    bstyle,
                    bw,
                    r,
                    px,
                    py,
                    if c.bold { "700" } else { "500" }
                );
            }
        };
        let _ = bd;
        format!(
            "--ic-fg:{};--ic-bg:{};--ic-bd:transparent;--ic-bd-style:none;--ic-bw:0px;--ic-r:{};--ic-px:{};--ic-py:{};--ic-fw:{};--ic-shadow:none",
            c.fg,
            c.bg,
            r,
            px,
            py,
            if c.bold { "700" } else { "500" }
        )
    }

    /// 解析 CSS 变量串（兼容网页完整变量与本项目紧凑写法）。
    pub fn from_css_vars(style: &str) -> Option<Self> {
        let mut fg: Option<String> = None;
        let mut bg: Option<String> = None;
        let mut bd_style: Option<String> = None;
        let mut bw_zero = false;
        let mut radius: Option<u16> = None;
        let mut bold = false;
        let mut any = false;
        for decl in style.split(';') {
            let Some((key, val)) = decl.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let val = val.trim();
            if !key.starts_with("--ic-") {
                continue;
            }
            any = true;
            match key.as_str() {
                "--ic-fg" => {
                    if let Some(hex) = normalize_hex(val) {
                        fg = Some(hex);
                    }
                }
                "--ic-bg" => {
                    if val.eq_ignore_ascii_case("transparent") {
                        bg = Some("transparent".into());
                    } else if let Some(hex) = normalize_hex(val) {
                        bg = Some(hex);
                    }
                }
                "--ic-bd-style" => bd_style = Some(val.to_ascii_lowercase()),
                "--ic-bw" => {
                    let n = val
                        .trim_end_matches("px")
                        .trim()
                        .parse::<f32>()
                        .unwrap_or(1.0);
                    bw_zero = n <= 0.01;
                }
                "--ic-r" => {
                    let n = val
                        .trim_end_matches("px")
                        .trim()
                        .parse::<f32>()
                        .unwrap_or(7.0)
                        .round() as u16;
                    radius = Some(if n >= 999 { 999 } else { n });
                }
                "--ic-fw" => {
                    let n = val.parse::<u32>().unwrap_or(500);
                    bold = n >= 600;
                }
                _ => {}
            }
        }
        if !any {
            return None;
        }
        let border = match bd_style.as_deref() {
            Some("none") => InlineCodeBorder::None,
            Some("dashed") => InlineCodeBorder::Dashed,
            _ if bw_zero => InlineCodeBorder::None,
            _ => InlineCodeBorder::Solid,
        };
        let mut c = InlineCodeCustom {
            fg: fg.unwrap_or_else(|| "#db2777".into()),
            bg: bg.unwrap_or_else(|| "#eef2ff".into()),
            border,
            radius: radius.unwrap_or(7),
            bold,
        }
        .sanitized();
        // 网页 `--ic-bg:transparent` 与 `--ic-bd-style:none` 表达无背景/无边框；
        // 自定义样式里明确给出 `--ic-bg` 才保留透明，未给时用默认淡紫。
        if !style.contains("--ic-bg") {
            c.bg = "#eef2ff".into();
        }
        Some(c)
    }
}

/// 一条行内代码的样式。
#[derive(Clone, Debug, PartialEq)]
pub enum InlineCodeStyle {
    /// 普通反引号行内代码：沿用项目既有紧凑样式（不是弹窗预设）。
    Legacy,
    Preset(InlineCodePreset),
    Custom(InlineCodeCustom),
}

impl Default for InlineCodeStyle {
    fn default() -> Self {
        Self::Legacy
    }
}

impl InlineCodeStyle {
    pub fn custom(c: InlineCodeCustom) -> Self {
        Self::Custom(c.sanitized())
    }

    /// 解析 `<code …>` 开标签；不是带 `ic-chip` 类的标签返回 `None`。
    pub fn from_open_tag(tag: &str) -> Option<Self> {
        let class = attr_value(tag, "class")?;
        if !class
            .split_whitespace()
            .any(|c| c.eq_ignore_ascii_case("ic-chip"))
        {
            return None;
        }
        if let Some(style) = attr_value(tag, "style")
            && let Some(c) = InlineCodeCustom::from_css_vars(&style)
        {
            return Some(Self::Custom(c.sanitized()));
        }
        let preset = attr_value(tag, "data-ic-preset").unwrap_or_else(|| "default".into());
        if preset.eq_ignore_ascii_case("custom") || preset.eq_ignore_ascii_case("mine") {
            return Some(Self::Custom(InlineCodeCustom::default()));
        }
        InlineCodePreset::from_id(&preset)
            .map(Self::Preset)
            .or(Some(Self::Preset(InlineCodePreset::Default)))
    }

    pub fn open_tag(&self) -> String {
        match self {
            Self::Legacy => "<code>".to_string(),
            Self::Preset(p) => format!("<code class=\"ic-chip\" data-ic-preset=\"{}\">", p.id()),
            Self::Custom(c) => format!(
                "<code class=\"ic-chip\" data-ic-preset=\"custom\" style=\"{}\">",
                c.to_css_vars()
            ),
        }
    }

    /// 源码里的完整片段（插入、HTML 导出共用）。
    pub fn source_html(&self, text: &str) -> String {
        format!("{}{}</code>", self.open_tag(), text)
    }

    /// 预览用：返回（预设 id / custom / mine, 自定义样式）。
    pub fn preview_style(&self) -> (Option<InlineCodePreset>, Option<InlineCodeCustom>) {
        match self {
            Self::Legacy => (Some(InlineCodePreset::Default), None),
            Self::Preset(p) => (Some(*p), None),
            Self::Custom(c) => (None, Some(c.clone().sanitized())),
        }
    }
}

/// 轻弹窗持久化偏好（对应网页 `markd-inline-code-prefs-v1`）。
///
/// `default_style` / `default_custom` 是「高级 → 行内代码」里配置的全局默认样式，
/// 决定普通反引号行内代码（`InlineCodeStyle::Legacy`）的渲染口径；`last` / `custom`
/// 仍只记录插入弹窗上一次的选择与「我的样式」，两者互不覆盖。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InlineCodePrefs {
    /// 上次使用的样式：预设 id / `"mine"` / `"__custom__"`。
    pub last: String,
    /// 「我的样式」（最近一次在自定义页签插入的样式）。
    pub custom: Option<InlineCodeCustom>,
    /// 全局默认样式：`"theme"`（跟随主题）/ 预设 id / `"custom"`。
    pub default_style: String,
    /// 全局默认样式的自定义参数（`default_style == "custom"` 时生效）。
    pub default_custom: Option<InlineCodeCustom>,
}

impl Default for InlineCodePrefs {
    fn default() -> Self {
        Self {
            last: "default".into(),
            custom: None,
            default_style: "theme".into(),
            default_custom: None,
        }
    }
}

impl InlineCodePrefs {
    pub fn sanitized(mut self) -> Self {
        if self.last.trim().is_empty() {
            self.last = "default".into();
        }
        self.custom = self.custom.map(|c| c.sanitized());
        let default = self.default_style.trim().to_ascii_lowercase();
        self.default_style = match default.as_str() {
            "theme" | "custom" => default,
            other if InlineCodePreset::from_id(other).is_some() => {
                InlineCodePreset::from_id(other).unwrap().id().to_string()
            }
            _ => "theme".into(),
        };
        self.default_custom = self.default_custom.map(|c| c.sanitized());
        self
    }

    /// 把全局默认样式解析成渲染层可直接消费的样式；`"theme"` 仍返回 `Legacy`。
    pub fn default_style(&self) -> InlineCodeStyle {
        let id = self.default_style.trim().to_ascii_lowercase();
        if id == "custom" || id == "__custom__" || id == "mine" {
            InlineCodeStyle::Custom(self.default_custom.clone().unwrap_or_default().sanitized())
        } else if let Some(p) = InlineCodePreset::from_id(&id) {
            InlineCodeStyle::Preset(p)
        } else {
            InlineCodeStyle::Legacy
        }
    }

    /// 更新全局默认样式，并同步插入弹窗的初始选中项（让「默认样式」与下一次插入一致）。
    pub fn set_default_style(&mut self, style: &InlineCodeStyle) {
        match style {
            InlineCodeStyle::Legacy => {
                self.default_style = "theme".into();
                self.last = "default".into();
            }
            InlineCodeStyle::Preset(p) => {
                self.default_style = p.id().into();
                self.last = p.id().into();
            }
            InlineCodeStyle::Custom(c) => {
                let c = c.clone().sanitized();
                self.default_style = "custom".into();
                self.default_custom = Some(c.clone());
                self.custom = Some(c);
                self.last = "__custom__".into();
            }
        }
    }
}

/// `#rgb` / `#rrggbb`（也接受 4/8 位并忽略 alpha）→ 小写 `#rrggbb`。
pub fn normalize_hex(v: &str) -> Option<String> {
    let v = v.trim();
    let hex = v.strip_prefix('#')?;
    let bytes = hex.as_bytes();
    let all_hex = bytes.iter().all(|b| b.is_ascii_hexdigit());
    if !all_hex {
        return None;
    }
    let (r, g, b) = match bytes.len() {
        3 => (
            u8::from_str_radix(&hex[0..1], 16).ok()? * 17,
            u8::from_str_radix(&hex[1..2], 16).ok()? * 17,
            u8::from_str_radix(&hex[2..3], 16).ok()? * 17,
        ),
        6 | 8 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        ),
        4 => (
            u8::from_str_radix(&hex[0..1], 16).ok()? * 17,
            u8::from_str_radix(&hex[1..2], 16).ok()? * 17,
            u8::from_str_radix(&hex[2..3], 16).ok()? * 17,
        ),
        _ => return None,
    };
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let n = name.len();
    let mut i = 1usize;
    while i + n <= bytes.len() {
        // 跳过标签内部引号里的内容，避免把 style 里的 `>` 当标签结束。
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            i += 1;
            while i < bytes.len() && bytes[i] != q {
                i += 1;
            }
            i += 1;
            continue;
        }
        if bytes[i].is_ascii_whitespace()
            && bytes.len() >= i + 1 + n + 1
            && bytes[i + 1..i + 1 + n].eq_ignore_ascii_case(name.as_bytes())
            && (bytes[i + 1 + n] == b'='
                || bytes[i + 1 + n].is_ascii_whitespace()
                || bytes[i + 1 + n] == b'>'
                || bytes[i + 1 + n] == b'/')
        {
            let mut k = i + 1 + n;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if k >= bytes.len() || bytes[k] != b'=' {
                i += 1;
                continue;
            }
            k += 1;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if k >= bytes.len() {
                return None;
            }
            if bytes[k] == b'"' || bytes[k] == b'\'' {
                let q = bytes[k];
                let start = k + 1;
                let end = tag[start..].find(q as char).map(|o| start + o)?;
                return Some(tag[start..end].to_string());
            }
            let start = k;
            while k < bytes.len()
                && !bytes[k].is_ascii_whitespace()
                && bytes[k] != b'>'
                && bytes[k] != b'/'
            {
                k += 1;
            }
            return Some(tag[start..k].to_string());
        }
        i += 1;
    }
    None
}

/// 从字符数组 `cs[i]` 起识别 `<code class="ic-chip" …>` 开标签。
/// 返回 `(标签字符数, 样式)`。
pub fn chip_open_tag_chars(cs: &[char], i: usize) -> Option<(usize, InlineCodeStyle)> {
    if cs.get(i) != Some(&'<') || cs.get(i + 1).map(|c| c.to_ascii_lowercase()) != Some('c') {
        return None;
    }
    let limit = (i + 2048).min(cs.len());
    let gt = (i + 2..limit).find(|&k| cs[k] == '>')?;
    let tag: String = cs[i..=gt].iter().collect();
    let rest = tag.strip_prefix('<')?;
    let name = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>();
    if !name.eq_ignore_ascii_case("code") {
        return None;
    }
    let style = InlineCodeStyle::from_open_tag(&tag)?;
    Some((gt + 1 - i, style))
}

/// 字节版 [`chip_open_tag_chars`]；返回 `(开标签字节区间, 样式)`。
pub fn chip_open_tag_bytes(
    text: &str,
    i: usize,
) -> Option<(std::ops::Range<usize>, InlineCodeStyle)> {
    if text.as_bytes().get(i) != Some(&b'<') {
        return None;
    }
    let rest = &text[i..];
    let lower = rest.as_bytes();
    if lower.len() < 6 || !lower[1..5].eq_ignore_ascii_case(b"code") {
        return None;
    }
    if !(lower[5].is_ascii_whitespace() || lower[5] == b'>') {
        return None;
    }
    let gt = rest[..rest.len().min(2048)].find('>')?;
    let tag = &rest[..=gt];
    let style = InlineCodeStyle::from_open_tag(tag)?;
    Some((i..i + gt + 1, style))
}

/// 从字符数组 `cs[i]` 起识别 `</code>`，返回标签字符数。
pub fn chip_close_tag_chars(cs: &[char], i: usize) -> Option<usize> {
    let close = ['<', '/', 'c', 'o', 'd', 'e', '>'];
    if i + close.len() > cs.len() {
        return None;
    }
    if cs[i..i + close.len()]
        .iter()
        .zip(close)
        .all(|(a, b)| a.to_ascii_lowercase() == b)
    {
        Some(close.len())
    } else {
        None
    }
}

pub fn chip_close_tag_bytes(text: &str, i: usize) -> Option<usize> {
    let b = text.as_bytes();
    if i + 7 <= b.len() && b[i..i + 7].eq_ignore_ascii_case(b"</code>") {
        Some(7)
    } else {
        None
    }
}

/// 从 `cs[i]` 起是不是完整芯片 `<code class="ic-chip" …>正文</code>`。
/// 返回 `(样式, 正文, 整段之后的字符下标)`。
pub fn chip_tag_chars(cs: &[char], i: usize) -> Option<(InlineCodeStyle, String, usize)> {
    let (open_len, style) = chip_open_tag_chars(cs, i)?;
    let from = i + open_len;
    let close = (from..cs.len()).find_map(|k| chip_close_tag_chars(cs, k).map(|n| (k, n)))?;
    let inner: String = cs[from..close.0].iter().collect();
    Some((style, inner, close.0 + close.1))
}

/// 字节版 [`chip_tag_chars`]：返回 `(样式, 正文字节区间, 整段之后的字节下标)`。
pub fn chip_tag_bytes(
    text: &str,
    i: usize,
) -> Option<(InlineCodeStyle, std::ops::Range<usize>, usize)> {
    let (open, style) = chip_open_tag_bytes(text, i)?;
    let from = open.end;
    let close = (from..text.len()).find_map(|k| chip_close_tag_bytes(text, k).map(|n| (k, n)))?;
    let inner = from..close.0;
    Some((style, inner, close.0 + close.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_style_defaults_to_theme_and_roundtrips_custom() {
        let mut prefs = InlineCodePrefs::default();
        assert_eq!(prefs.default_style(), InlineCodeStyle::Legacy);
        prefs.set_default_style(&InlineCodeStyle::Preset(InlineCodePreset::Pill));
        assert_eq!(
            prefs.default_style(),
            InlineCodeStyle::Preset(InlineCodePreset::Pill)
        );
        assert_eq!(prefs.last, "pill");
        let custom = InlineCodeCustom {
            fg: "#059669".into(),
            bg: "transparent".into(),
            border: InlineCodeBorder::Dashed,
            radius: 12,
            bold: true,
        };
        prefs.set_default_style(&InlineCodeStyle::Custom(custom.clone()));
        assert_eq!(
            prefs.default_style(),
            InlineCodeStyle::Custom(custom.clone().sanitized())
        );
        assert_eq!(prefs.default_style, "custom");
        assert_eq!(prefs.last, "__custom__");
        // 旧配置没有 default_style / default_custom 字段时按跟随主题补齐。
        let old: InlineCodePrefs = serde_json::from_str(r#"{"last":"soft"}"#).unwrap();
        assert_eq!(old.default_style, "theme");
        assert_eq!(old.default_style(), InlineCodeStyle::Legacy);
        assert_eq!(old.last, "soft");
        prefs.set_default_style(&InlineCodeStyle::Legacy);
        assert_eq!(prefs.default_style(), InlineCodeStyle::Legacy);
        assert_eq!(prefs.last, "default");
    }

    #[test]
    fn preset_roundtrip_and_parse() {
        for p in InlineCodePreset::ALL {
            let style = InlineCodeStyle::Preset(p);
            let html = style.source_html("const x = 1");
            let chars: Vec<char> = html.chars().collect();
            let (got, inner, end) = chip_tag_chars(&chars, 0).expect("应识别芯片");
            assert_eq!(got, style);
            assert_eq!(inner, "const x = 1");
            assert_eq!(end, chars.len());
        }
    }

    #[test]
    fn custom_css_vars_roundtrip() {
        let c = InlineCodeCustom {
            fg: "#4f46e5".into(),
            bg: "transparent".into(),
            border: InlineCodeBorder::Dashed,
            radius: 999,
            bold: true,
        };
        let style = InlineCodeStyle::Custom(c.clone());
        let html = style.source_html("x");
        let chars: Vec<char> = html.chars().collect();
        let (got, inner, _) = chip_tag_chars(&chars, 0).unwrap();
        assert_eq!(inner, "x");
        assert_eq!(got, style);
    }

    #[test]
    fn web_full_css_vars_are_understood() {
        let tag = r#"<code class="ic-chip" data-ic-preset="custom" style="--ic-fg:#059669;--ic-bg:#ecfdf5;--ic-bd:color-mix(in srgb, #059669 36%, transparent);--ic-bd-style:solid;--ic-bw:1px;--ic-r:12px;--ic-px:6px;--ic-py:1.5px;--ic-fw:700;--ic-shadow:none">ok</code>"#;
        let open = tag.split(">ok").next().unwrap();
        assert!(InlineCodeStyle::from_open_tag(open).is_some());
        let cs: Vec<char> = tag.chars().collect();
        let (got, inner, _) = chip_tag_chars(&cs, 0).unwrap();
        assert_eq!(inner, "ok");
        match got {
            InlineCodeStyle::Custom(c) => {
                assert_eq!(c.fg, "#059669");
                assert_eq!(c.bg, "#ecfdf5");
                assert_eq!(c.border, InlineCodeBorder::Solid);
                assert_eq!(c.radius, 12);
                assert!(c.bold);
            }
            other => panic!("应解析为自定义样式: {other:?}"),
        }
    }
}
