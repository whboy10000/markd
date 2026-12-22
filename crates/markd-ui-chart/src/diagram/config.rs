//! Mermaid frontmatter 配置解析与主题派生。
//!
//! Mermaid Studio 把主题、字体、间距等配置写在围栏正文开头的 YAML frontmatter
//! （`--- config: ... ---`）。渲染图表前解析成 `MermaidConfig`，据此派生一套
//! 供自绘渲染器使用的 `Theme` 与布局参数，让配置真正反映到画面上。

use super::*;
use markd_core_theme::theme::{Theme, ThemeKind};

/// 从 Mermaid frontmatter 解析出的渲染配置。
#[derive(Clone, Debug, Default)]
pub struct MermaidConfig {
    pub theme_name: Option<String>,
    pub primary_color: Option<[u8; 3]>,
    pub primary_text_color: Option<[u8; 3]>,
    pub primary_border_color: Option<[u8; 3]>,
    pub line_color: Option<[u8; 3]>,
    pub secondary_color: Option<[u8; 3]>,
    pub tertiary_color: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
    pub font_family: Option<String>,
    pub font_size: Option<u32>,
    pub node_spacing: Option<u32>,
    pub rank_spacing: Option<u32>,
    pub padding: Option<u32>,
    pub diagram_padding: Option<u32>,
    pub wrapping_width: Option<u32>,
    pub curve: Option<String>,
    pub look_hand_drawn: bool,
    pub layout: Option<String>,
    pub html_labels: Option<bool>,
    pub title: Option<String>,
}

impl MermaidConfig {
    /// 解析源码里的 YAML frontmatter（没有或未闭合时返回默认配置）。
    pub fn parse(code: &str) -> Self {
        let (yaml, _) = split_mermaid_frontmatter(code);
        let Some(yaml) = yaml else {
            return Self::default();
        };
        let mut cfg = Self::default();
        let mut sec = Section::Top;
        for raw in yaml.lines() {
            if raw.trim().is_empty() {
                continue;
            }
            let indent = raw.len() - raw.trim_start().len();
            let line = raw.trim();
            if indent == 0 {
                if line == "config:" {
                    sec = Section::Config;
                    continue;
                }
                if let Some((k, v)) = split_kv(line) {
                    if k == "title" {
                        cfg.title = Some(unquote(v));
                    } else {
                        apply_kv(&mut cfg, k, v, &mut sec);
                    }
                }
                continue;
            }
            if indent == 2 {
                if line == "themeVariables:" {
                    sec = Section::ThemeVars;
                    continue;
                }
                if line == "flowchart:" {
                    sec = Section::Flowchart;
                    continue;
                }
                if line == "elk:" {
                    sec = Section::Elk;
                    continue;
                }
                if line.ends_with(':') {
                    sec = Section::Other;
                    continue;
                }
                if let Some((k, v)) = split_kv(line) {
                    apply_kv(&mut cfg, k, v, &mut sec);
                }
                continue;
            }
            match sec {
                Section::ThemeVars => {
                    if let Some((k, v)) = split_kv(line) {
                        let rgb = parse_hex(v);
                        match (k, rgb) {
                            ("primaryColor", Some(c)) => cfg.primary_color = Some(c),
                            ("primaryTextColor", Some(c)) => cfg.primary_text_color = Some(c),
                            ("primaryBorderColor", Some(c)) => cfg.primary_border_color = Some(c),
                            ("lineColor", Some(c)) => cfg.line_color = Some(c),
                            ("secondaryColor", Some(c)) => cfg.secondary_color = Some(c),
                            ("tertiaryColor", Some(c)) => cfg.tertiary_color = Some(c),
                            ("background", Some(c)) => cfg.background = Some(c),
                            _ => {}
                        }
                    }
                }
                Section::Flowchart => {
                    if let Some((k, v)) = split_kv(line) {
                        match k {
                            "nodeSpacing" => cfg.node_spacing = v.parse().ok(),
                            "rankSpacing" => cfg.rank_spacing = v.parse().ok(),
                            "padding" => cfg.padding = v.parse().ok(),
                            "diagramPadding" => cfg.diagram_padding = v.parse().ok(),
                            "wrappingWidth" => cfg.wrapping_width = v.parse().ok(),
                            "htmlLabels" => cfg.html_labels = Some(v != "false"),
                            _ => {}
                        }
                    }
                }
                Section::Elk => {
                    if let Some((k, v)) = split_kv(line) {
                        if k == "mergeEdges" {
                            let _ = v;
                        }
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    /// 是否声明了任何影响配色的主题配置。
    pub fn has_theme_config(&self) -> bool {
        self.theme_name.is_some()
            || self.primary_color.is_some()
            || self.primary_text_color.is_some()
            || self.primary_border_color.is_some()
            || self.line_color.is_some()
            || self.secondary_color.is_some()
            || self.tertiary_color.is_some()
            || self.background.is_some()
    }

    /// 派生一套供自绘图表使用的 Theme：按 Mermaid 内置主题取基底，再叠加
    /// `themeVariables` 覆盖。没有主题配置时保持当前编辑器主题不变。
    pub fn apply_theme(&self, base: &Theme) -> Theme {
        if !self.has_theme_config() {
            return base.clone();
        }
        let name = self
            .theme_name
            .as_deref()
            .unwrap_or("default")
            .to_ascii_lowercase();
        let (mut t, mut palette, mut text, mut border, mut line, mut bg) = match name.as_str() {
            "dark" => (
                Theme::get(ThemeKind::Dark),
                vec![
                    [0x1F, 0x20, 0x20],
                    [0x2A, 0x2F, 0x3A],
                    [0x26, 0x32, 0x3F],
                    [0x32, 0x2C, 0x3F],
                    [0x26, 0x3A, 0x32],
                ],
                [0xE0, 0xE0, 0xE0],
                [0x81, 0xB1, 0xDB],
                [0xB5, 0xB5, 0xB5],
                [0x33, 0x33, 0x33],
            ),
            "forest" => (
                Theme::get(ThemeKind::Light),
                vec![
                    [0xCD, 0xE4, 0x98],
                    [0xC9, 0xF2, 0xC0],
                    [0xB2, 0xDF, 0x8A],
                    [0xE6, 0xF5, 0xC9],
                    [0xA8, 0xD5, 0xA2],
                ],
                [0x33, 0x33, 0x33],
                [0x13, 0x54, 0x0C],
                [0x2D, 0x6A, 0x2D],
                [0xF5, 0xF5, 0xF5],
            ),
            "neutral" => (
                Theme::get(ThemeKind::Light),
                vec![
                    [0xEE, 0xEE, 0xEE],
                    [0xE5, 0xE5, 0xE5],
                    [0xDD, 0xDD, 0xDD],
                    [0xD5, 0xD5, 0xD5],
                    [0xF3, 0xF3, 0xF3],
                ],
                [0x33, 0x33, 0x33],
                [0xCC, 0xCC, 0xCC],
                [0x66, 0x66, 0x66],
                [0xF5, 0xF5, 0xF5],
            ),
            _ => (
                Theme::get(ThemeKind::Light),
                vec![
                    [0xEC, 0xEC, 0xFF],
                    [0xFF, 0xFF, 0xDE],
                    [0xE8, 0xF5, 0xE9],
                    [0xDB, 0xEA, 0xFE],
                    [0xDC, 0xF5, 0xDA],
                ],
                [0x33, 0x33, 0x33],
                [0x93, 0x70, 0xDB],
                [0x33, 0x33, 0x33],
                [0xFF, 0xFF, 0xFF],
            ),
        };
        // 保留编辑器字号/行高设置，只替换配色。
        t.body = base.body;
        t.mono = base.mono;
        t.line_height = base.line_height;
        if let Some(c) = self.primary_color {
            palette[0] = c;
        }
        if let Some(c) = self.secondary_color {
            palette[1] = c;
        }
        if let Some(c) = self.tertiary_color {
            palette[2] = c;
        }
        if let Some(c) = self.primary_text_color {
            text = c;
        }
        if let Some(c) = self.primary_border_color {
            border = c;
        }
        if let Some(c) = self.line_color {
            line = c;
        }
        if let Some(c) = self.background {
            bg = c;
        }
        let col = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
        t.bg = col(bg);
        t.code_bg = col(bg);
        t.panel = col(bg);
        t.text = col(text);
        t.heading = col(text);
        t.border = col(border);
        t.accent = col(border);
        t.link = col(border);
        t.dim = col(line);
        t.diagram_colors = Some(palette.into_iter().map(col).collect());
        t
    }

    /// 字号（像素）：Mermaid 默认 16 → 自绘约 12px。
    pub fn font_px(&self) -> f32 {
        (self.font_size.unwrap_or(16) as f32 * 0.75).clamp(9.0, 32.0)
    }
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once(':')?;
    Some((k.trim(), v.trim()))
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"'))
            || (v.starts_with('\'') && v.ends_with('\'')))
    {
        let inner = &v[1..v.len() - 1];
        if v.starts_with('"') {
            inner.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            inner.to_string()
        }
    } else {
        v.to_string()
    }
}

fn parse_hex(v: &str) -> Option<[u8; 3]> {
    let s = unquote(v);
    let s = s.trim().trim_start_matches('#');
    if s.len() < 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&s[0..2], 16).ok()?,
        u8::from_str_radix(&s[2..4], 16).ok()?,
        u8::from_str_radix(&s[4..6], 16).ok()?,
    ])
}


#[derive(Clone, Copy, PartialEq)]
enum Section {
    Top,
    Config,
    ThemeVars,
    Flowchart,
    Elk,
    Other,
}

fn apply_kv(cfg: &mut MermaidConfig, k: &str, v: &str, sec: &mut Section) {
    let _ = sec;
    match k {
        "theme" => cfg.theme_name = Some(unquote(v)),
        "look" => cfg.look_hand_drawn = unquote(v) == "handDrawn",
        "layout" => cfg.layout = Some(unquote(v)),
        "curve" => {
            let s = unquote(v);
            cfg.curve = (!s.is_empty()).then_some(s);
        }
        "fontFamily" => {
            let s = unquote(v);
            cfg.font_family = (!s.is_empty()).then_some(s);
        }
        "fontSize" => cfg.font_size = v.parse().ok(),
        "lineHops" | "groupTitlePosition" => {}
        "htmlLabels" if *sec != Section::Flowchart => cfg.html_labels = Some(v != "false"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_studio_frontmatter_and_derives_dark_theme() {
        let src = r##"---
config:
  layout: "dagre"
  look: handDrawn
  curve: "basis"
  theme: "dark"
  fontSize: 20
  themeVariables:
    primaryColor: "#112233"
    primaryTextColor: "#F1F2F3"
    primaryBorderColor: "#445566"
    lineColor: "#778899"
    background: "#101010"
  flowchart:
    nodeSpacing: 80
    rankSpacing: 60
title: "测试标题"
---
flowchart LR
    A --> B"##;
        let cfg = MermaidConfig::parse(src);
        assert_eq!(cfg.theme_name.as_deref(), Some("dark"));
        assert_eq!(cfg.layout.as_deref(), Some("dagre"));
        assert!(cfg.look_hand_drawn);
        assert_eq!(cfg.curve.as_deref(), Some("basis"));
        assert_eq!(cfg.font_size, Some(20));
        assert_eq!(cfg.node_spacing, Some(80));
        assert_eq!(cfg.rank_spacing, Some(60));
        assert_eq!(cfg.primary_color, Some([0x11, 0x22, 0x33]));
        assert_eq!(cfg.background, Some([0x10, 0x10, 0x10]));
        assert_eq!(cfg.title.as_deref(), Some("测试标题"));
        assert_eq!(cfg.font_px(), 15.0);
        assert!(cfg.has_theme_config());

        let base = Theme::get(markd_core_theme::theme::ThemeKind::Light);
        let t = cfg.apply_theme(&base);
        assert_eq!(t.code_bg, Color32::from_rgb(0x10, 0x10, 0x10));
        assert_eq!(t.text, Color32::from_rgb(0xF1, 0xF2, 0xF3));
        assert_eq!(t.border, Color32::from_rgb(0x44, 0x55, 0x66));
        assert_eq!(t.dim, Color32::from_rgb(0x77, 0x88, 0x99));
        let pal = t.diagram_colors.clone().expect("custom palette");
        assert_eq!(pal[0], Color32::from_rgb(0x11, 0x22, 0x33));
    }

    #[test]
    fn plain_mermaid_without_frontmatter_keeps_base_theme() {
        let cfg = MermaidConfig::parse("flowchart LR\n A --> B");
        assert!(!cfg.has_theme_config());
        let base = Theme::get(markd_core_theme::theme::ThemeKind::Dark);
        let t = cfg.apply_theme(&base);
        assert_eq!(t.code_bg, base.code_bg);
        assert!(t.diagram_colors.is_none());
    }
}
