//! 样式层：把 Config + Theme 解析成文档级的样式令牌。
//!
//! 优先级：frontmatter 导出预设 < 文档配置 < 导出面板（SelfPdfOptions）。

use markd_core::theme::{
    HeadingAlign, Theme, heading_family_name,
};
use markd_core::workspace::Config;
use markd_core_ast::html_style;
use serde::{Deserialize, Serialize};

use crate::tree::Rgba;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FamilyRole {
    Proportional,
    Monospace,
    /// egui 具名字族（如 `markd-bold` / `markd-hb-...`）。
    Named(String),
}

impl FamilyRole {
    pub fn key(&self) -> String {
        match self {
            FamilyRole::Proportional => "proportional".to_string(),
            FamilyRole::Monospace => "monospace".to_string(),
            FamilyRole::Named(n) => n.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyleSpec {
    pub family: FamilyRole,
    pub size: f32,
    pub color: Rgba,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub underline_color: Option<Rgba>,
    pub strike: bool,
    pub highlight: Option<Rgba>,
    pub background: Option<Rgba>,
    pub link: Option<String>,
    /// 相对基线的位移（负值上标、正值下标），单位 em。
    pub baseline_shift: f32,
    pub letter_spacing: f32,
}

impl TextStyleSpec {
    pub fn new(family: FamilyRole, size: f32, color: Rgba) -> Self {
        Self {
            family,
            size,
            color,
            bold: false,
            italic: false,
            underline: false,
            underline_color: None,
            strike: false,
            highlight: None,
            background: None,
            link: None,
            baseline_shift: 0.0,
            letter_spacing: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignSpec {
    Left,
    Center,
    Right,
}

impl From<HeadingAlign> for AlignSpec {
    fn from(a: HeadingAlign) -> Self {
        match a {
            HeadingAlign::Left => AlignSpec::Left,
            HeadingAlign::Center => AlignSpec::Center,
            HeadingAlign::Right => AlignSpec::Right,
        }
    }
}

impl From<markd_core_ast::ast::Align> for AlignSpec {
    fn from(a: markd_core_ast::ast::Align) -> Self {
        match a {
            markd_core_ast::ast::Align::Left => AlignSpec::Left,
            markd_core_ast::ast::Align::Center => AlignSpec::Center,
            markd_core_ast::ast::Align::Right => AlignSpec::Right,
        }
    }
}

pub struct StyleResolver {
    pub theme: Theme,
    pub config: Config,
    /// 正文 px → pt 的换算系数（PDF 用 72dpi，CSS px = 0.75pt）。
    pub px_to_pt: f32,
}

impl StyleResolver {
    pub fn new(theme: Theme, config: Config) -> Self {
        Self {
            theme,
            config,
            px_to_pt: 0.75,
        }
    }

    /// 与 `MarkdApp::rebuild_theme` 完全同口径：颜色覆盖 + 字号/行距/标题/段落/引用/列表。
    pub fn build_theme(config: &Config) -> Theme {
        let mut theme =
            Theme::get_with_overrides(config.theme, &config.color_overrides);
        theme.body = config.font_size;
        theme.mono = config.font_size;
        theme.line_height = config.line_height.clamp(1.0, 2.4);
        theme.heading_styles = config.heading_styles.clone();
        theme.paragraph = config.paragraph.clone();
        theme.paragraph.spacing =
            markd_core::workspace::clamp_block_spacing(config.block_spacing);
        theme.paragraph.lh =
            markd_core::workspace::clamp_block_inner_spacing(config.block_inner_spacing);
        theme.apply_quote_style(&config.quote_style);
        theme.apply_list_style(&config.list_style);
        theme
    }

    pub fn rgb(c: egui::Color32) -> Rgba {
        Rgba::from_color32(c)
    }

    pub fn pt(&self, px: f32) -> f32 {
        px * self.px_to_pt
    }

    pub fn body_size_pt(&self) -> f32 {
        self.pt(self.config.paragraph.size.max(1.0))
    }

    pub fn body_lh(&self) -> f32 {
        self.config.paragraph.lh.clamp(1.0, 3.0)
    }

    pub fn block_spacing_pt(&self) -> f32 {
        self.pt(self.config.block_spacing.max(0.0))
    }

    pub fn body_style(&self) -> TextStyleSpec {
        let p = &self.config.paragraph;
        let mut s = TextStyleSpec::new(
            FamilyRole::Named(heading_family_name(&p.cjk, &p.latin, p.bold)),
            self.pt(p.size),
            Self::rgb(self.theme.text),
        );
        s.bold = p.bold;
        s.underline = p.underline;
        s.italic = p.italic;
        s
    }

    pub fn heading_style(&self, level: u8) -> (TextStyleSpec, AlignSpec, f32, f32, f32) {
        let lv = level.clamp(1, 6);
        let st = &self.config.heading_styles[(lv - 1) as usize];
        let mut s = TextStyleSpec::new(
            FamilyRole::Named(heading_family_name(&st.cjk, &st.latin, st.bold)),
            self.pt(st.size),
            Self::rgb(self.theme.heading_text_color(lv)),
        );
        s.bold = st.bold;
        s.underline = st.underline;
        // 标题颜色：主题里对标题的覆盖（如果与正文相同也照用）。
        if self.theme.heading != self.theme.text {
            s.color = Self::rgb(self.theme.heading);
        }
        let before = self.pt(st.margin_before());
        let after = self.pt(st.margin_after());
        (s, st.align.into(), st.lh.clamp(1.0, 3.0), before, after)
    }

    pub fn code_style(&self, role: &str, bold: bool) -> TextStyleSpec {
        let base = match role {
            "inline" => &self.config.code_font_inline,
            "group" => &self.config.code_font_group,
            _ => &self.config.code_font_block,
        };
        let role = if bold {
            FamilyRole::Named("markd-code-bold".to_string())
        } else if self.config.code_font_block == *base && base == "jetbrains-mono" {
            FamilyRole::Monospace
        } else if base == "jetbrains-mono" {
            FamilyRole::Monospace
        } else {
            FamilyRole::Named(format!("markd-code-{}", base.replace('-', "_")))
        };
        let mut s = TextStyleSpec::new(
            role,
            self.pt(self.config.font_size),
            Self::rgb(self.theme.text),
        );
        s.bold = bold;
        s
    }

    pub fn mono_font_size_pt(&self) -> f32 {
        self.pt(self.config.font_size)
    }

    pub fn inline_code_style(&self) -> TextStyleSpec {
        self.code_style("inline", false)
    }

    /// 内联 `Inline::Span` 的 CSS 覆盖。
    pub fn apply_span_css(&self, base: &TextStyleSpec, tag: &str) -> TextStyleSpec {
        let css = html_style::style_of(tag, self.config.paragraph.size.max(1.0));
        let mut s = base.clone();
        if let Some([r, g, b]) = css.color {
            s.color = Rgba::rgb(r, g, b);
        }
        if let Some(px) = css.font_size_px {
            s.size = self.pt(px);
        }
        if let Some([r, g, b]) = css.background {
            s.background = Some(Rgba::rgb(r, g, b));
        }
        s
    }

    pub fn html_color(&self, hex: &str) -> Option<Rgba> {
        html_style::css_color(hex).map(|[r, g, b]| Rgba::rgb(r, g, b))
    }

    pub fn quote_bg(&self) -> Rgba {
        Self::rgb(self.theme.quote_bg)
    }
}