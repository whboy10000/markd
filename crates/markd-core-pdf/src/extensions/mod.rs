//! 通用扩展框架：不为每种扩展语法新增 IR enum。
//! 扩展只声明识别规则 + 模板 + Constraints，分页仍由分页器唯一决定。

use markd_core_ast::ast::{Block, Inline};

use crate::style::TextStyleSpec;
use crate::tree::{AttrMap, Constraints, Rgba};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateId {
    FramedBlock,
    Figure,
    Grid,
    CodeSurface,
    Tabular,
    InlineBadge,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ExtensionStyle {
    pub fill: Option<Rgba>,
    pub border: Option<Rgba>,
    pub text: Option<Rgba>,
    pub accent: Option<Rgba>,
    pub radius: f32,
    pub padding: f32,
    pub border_width: f32,
}

impl Default for ExtensionStyle {
    fn default() -> Self {
        Self {
            fill: None,
            border: None,
            text: None,
            accent: None,
            radius: 6.0,
            padding: 8.0,
            border_width: 1.0,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ExtensionSpec {
    pub kind: String,
    pub id: Option<String>,
    pub attrs: AttrMap,
    pub template: TemplateId,
    pub constraints: Constraints,
    pub style: ExtensionStyle,
}

#[derive(Clone, Debug)]
pub struct ExtensionInline {
    pub kind: String,
    pub text: String,
    pub attrs: AttrMap,
    pub style: ExtensionStyle,
}

/// 扩展实现：可同时声明块级与行内个性化语法。
pub trait Extension: Send + Sync {
    fn id(&self) -> &str;
    fn block(&self, _block: &Block) -> Option<ExtensionSpec> {
        None
    }
    fn inline(&self, _inline: &Inline) -> Option<ExtensionInline> {
        None
    }
}

#[derive(Default)]
pub struct ExtensionRegistry {
    pub extensions: Vec<Box<dyn Extension>>,
}

impl ExtensionRegistry {
    pub fn with_defaults() -> Self {
        let mut r = Self::default();
        r.register(Box::new(examples::NoteCardBlock));
        r.register(Box::new(examples::BadgeInline));
        r
    }

    pub fn register(&mut self, ext: Box<dyn Extension>) {
        if self.extensions.iter().all(|e| e.id() != ext.id()) {
            self.extensions.push(ext);
        }
    }

    pub fn resolve_block(&self, block: &Block) -> Option<ExtensionSpec> {
        self.extensions.iter().find_map(|e| e.block(block))
    }

    pub fn resolve_inline(&self, inline: &Inline) -> Option<ExtensionInline> {
        self.extensions.iter().find_map(|e| e.inline(inline))
    }
}

/// 两个示例扩展声明（可在 `extensions/` 下独立增删）：
/// - 块级：`<div class="note-card">…</div>` → FramedBlock 模板；
/// - 行内：`<span class="badge">Beta</span>` → InlineBadge 模板。
pub mod examples {
    use super::*;
    use markd_core_ast::html_style::tag_attr;

    pub struct NoteCardBlock;

    impl Extension for NoteCardBlock {
        fn id(&self) -> &str {
            "example.note-card"
        }
        fn block(&self, block: &Block) -> Option<ExtensionSpec> {
            let Block::Div { tag, .. } = block else {
                return None;
            };
            let class = tag_attr(tag, "class").unwrap_or_default();
            let kind = tag_attr(tag, "data-export-kind").unwrap_or_default();
            if !(class
                .split_whitespace()
                .any(|c| c == "note-card" || c == "export-card")
                || kind == "note-card")
            {
                return None;
            }
            let mut attrs = AttrMap::new();
            if let Some(t) = tag_attr(tag, "data-title") {
                attrs.insert("title", t);
            }
            if let Some(c) = &tag_attr(tag, "class") {
                attrs.insert("class", c.clone());
            }
            let mut style = ExtensionStyle::default();
            if let Some([r, g, b]) = tag_attr(tag, "style").and_then(|s| extract_css_color(&s)) {
                style.fill = Some(Rgba::rgb(r, g, b));
            }
            Some(ExtensionSpec {
                kind: "note-card".into(),
                id: Some("note-card".into()),
                attrs,
                template: TemplateId::FramedBlock,
                constraints: Constraints {
                    keep_together: false,
                    orphan_lines: 2,
                    widow_lines: 2,
                    ..Default::default()
                },
                style,
            })
        }
    }

    pub struct BadgeInline;

    impl Extension for BadgeInline {
        fn id(&self) -> &str {
            "example.badge"
        }
        fn inline(&self, inline: &Inline) -> Option<ExtensionInline> {
            let Inline::Span { tag, content } = inline else {
                return None;
            };
            let class = tag_attr(tag, "class").unwrap_or_default();
            let kind = tag_attr(tag, "data-export-kind").unwrap_or_default();
            if !(class
                .split_whitespace()
                .any(|c| c == "badge" || c == "inline-badge")
                || kind == "badge")
            {
                return None;
            }
            let mut text = String::new();
            for i in content {
                if let Inline::Text(t) = i {
                    text.push_str(t);
                }
            }
            let mut attrs = AttrMap::new();
            for k in ["data-color", "data-label", "title"] {
                if let Some(v) = tag_attr(tag, k) {
                    attrs.insert(k, v);
                }
            }
            let mut style = ExtensionStyle::default();
            style.radius = 9.0;
            style.padding = 4.0;
            if let Some(c) = attrs
                .get("data-color")
                .and_then(|s| markd_core_ast::html_style::css_color(s))
            {
                style.accent = Some(Rgba::rgb(c[0], c[1], c[2]));
                style.fill = Some(Rgba::rgba(c[0], c[1], c[2], 36));
            }
            Some(ExtensionInline {
                kind: "badge".into(),
                text: if text.is_empty() {
                    attrs.get("data-label").unwrap_or("Badge").to_string()
                } else {
                    text
                },
                attrs,
                style,
            })
        }
    }

    fn extract_css_color(style: &str) -> Option<[u8; 3]> {
        for part in style.split(';') {
            let mut kv = part.splitn(2, ':');
            let k = kv.next()?.trim().to_ascii_lowercase();
            let v = kv.next()?.trim();
            if k == "background" || k == "background-color" {
                if let Some(c) = markd_core_ast::html_style::css_color(v) {
                    return Some(c);
                }
            }
        }
        None
    }
}

/// 供模板渲染取的扩展行内样式。
#[allow(dead_code)]
pub fn badge_text_style(base: &TextStyleSpec, ext: &ExtensionInline) -> TextStyleSpec {
    let mut s = base.clone();
    if let Some(c) = ext.style.text {
        s.color = c;
    }
    if let Some(c) = ext.style.accent {
        s.color = c;
    }
    s
}
