//! LayoutTree：排版层与渲染层之间唯一的数据契约。
//!
//! 所有坐标都使用左上原点、单位 pt（PDF 坐标转换只在渲染层做一次）。

use serde::{Deserialize, Serialize};

pub type Pt = f32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: Pt,
    pub y: Pt,
}

impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub w: Pt,
    pub h: Pt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: Pt,
    pub y: Pt,
    pub w: Pt,
    pub h: Pt,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn from_ltrb(l: f32, t: f32, r: f32, b: f32) -> Self {
        Self {
            x: l,
            y: t,
            w: (r - l).max(0.0),
            h: (b - t).max(0.0),
        }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn translate(&self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..*self
        }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub fn from_color32(c: egui::Color32) -> Self {
        Self {
            r: c.r(),
            g: c.g(),
            b: c.b(),
            a: c.a(),
        }
    }
    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
    pub fn is_transparent(&self) -> bool {
        self.a == 0
    }
}

/// 字体在 [`crate::font::FontTable`] 中的键。
pub type FontKey = usize;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TextContent {
    /// 文本按当前字体 cmap 编码；保留自然 kerning（printpdf 自动处理）。
    Literal(String),
    /// 预定位字形 id（构建后可直接写入 TJ；cid 用于 ToUnicode）。
    Glyphs(Vec<GlyphRef>),
    /// 延迟解析（模板占位/页码）。
    Deferred(String),
}

/// 页面级旋转水印：center 为页面坐标系中心，angle_deg 为逆时针角度。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatermarkPrim {
    pub text: String,
    pub font: FontKey,
    pub size: Pt,
    pub color: Rgba,
    pub center_x: Pt,
    pub center_y: Pt,
    pub angle_deg: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlyphRef {
    pub gid: u16,
    pub cid: String,
    pub offset: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub font: FontKey,
    pub size: Pt,
    pub color: Rgba,
    pub origin: Point,
    pub content: TextContent,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strike: bool,
    #[serde(default)]
    pub letter_spacing: f32,
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FillRect {
    pub rect: Rect,
    pub color: Rgba,
    #[serde(default)]
    pub radius: f32,
    #[serde(default)]
    pub stroke: Option<(Rgba, f32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrokeLine {
    pub from: Point,
    pub to: Point,
    pub color: Rgba,
    pub width: f32,
    #[serde(default)]
    pub dash: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImagePrim {
    /// 资源表里的 key（解码后的位图）。
    pub asset: String,
    pub rect: Rect,
    #[serde(default)]
    pub opacity: f32,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VectorPath {
    /// 一个或多个子路径（每个子路径是一组点；坐标系左上原点）。
    pub contours: Vec<Vec<Point>>,
    #[serde(default)]
    pub fill: Option<Rgba>,
    #[serde(default)]
    pub stroke: Option<Rgba>,
    #[serde(default)]
    pub stroke_width: f32,
    #[serde(default)]
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkAnnot {
    pub rect: Rect,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlineItem {
    pub level: u8,
    pub title: String,
    pub page: usize,
    pub y: Pt,
}

/// 七种渲染原语：渲染层只需把这七种翻成 printpdf Op，不感知 Markdown 语法。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DrawPrim {
    TextRun(TextRun),
    FillRect(FillRect),
    StrokeLine(StrokeLine),
    Image(ImagePrim),
    VectorPath(VectorPath),
    LinkAnnot(LinkAnnot),
    Outline(OutlineItem),
    Watermark(WatermarkPrim),
}

impl DrawPrim {
    pub fn shifted(&self, dx: f32, dy: f32) -> Self {
        match self {
            DrawPrim::TextRun(t) => {
                let mut t = t.clone();
                t.origin.x += dx;
                t.origin.y += dy;
                DrawPrim::TextRun(t)
            }
            DrawPrim::FillRect(r) => {
                let mut r = r.clone();
                r.rect = r.rect.translate(dx, dy);
                DrawPrim::FillRect(r)
            }
            DrawPrim::StrokeLine(l) => {
                let mut l = l.clone();
                l.from.x += dx;
                l.from.y += dy;
                l.to.x += dx;
                l.to.y += dy;
                DrawPrim::StrokeLine(l)
            }
            DrawPrim::Image(i) => {
                let mut i = i.clone();
                i.rect = i.rect.translate(dx, dy);
                DrawPrim::Image(i)
            }
            DrawPrim::VectorPath(p) => {
                let mut p = p.clone();
                for contour in &mut p.contours {
                    for pt in contour {
                        pt.x += dx;
                        pt.y += dy;
                    }
                }
                DrawPrim::VectorPath(p)
            }
            DrawPrim::LinkAnnot(a) => {
                let mut a = a.clone();
                a.rect = a.rect.translate(dx, dy);
                DrawPrim::LinkAnnot(a)
            }
            DrawPrim::Outline(o) => {
                let mut o = o.clone();
                o.y += dy;
                DrawPrim::Outline(o)
            }
            DrawPrim::Watermark(w) => {
                let mut w = w.clone();
                w.center_x += dx;
                w.center_y += dy;
                DrawPrim::Watermark(w)
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageBands {
    pub prims: Vec<DrawPrim>,
    pub header: Vec<DrawPrim>,
    pub footer: Vec<DrawPrim>,
}

impl PageBands {
    pub fn all_prims(&self) -> impl Iterator<Item = &DrawPrim> {
        self.header
            .iter()
            .chain(self.prims.iter())
            .chain(self.footer.iter())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfPageTree {
    pub width: Pt,
    pub height: Pt,
    pub background: Rgba,
    pub bands: PageBands,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutTree {
    pub pages: Vec<PdfPageTree>,
    /// 可提取的大纲/书签（PDF Outline 原语 + 元数据）。
    pub outline: Vec<OutlineItem>,
}

/// 通用扩展节点（不为每种扩展语法新增 IR enum）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttrMap {
    pub attrs: std::collections::BTreeMap<String, String>,
}

impl AttrMap {
    pub fn new() -> Self {
        Self {
            attrs: Default::default(),
        }
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.attrs.get(k).map(|s| s.as_str())
    }
    pub fn insert(&mut self, k: impl Into<String>, v: impl Into<String>) {
        self.attrs.insert(k.into(), v.into());
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Constraints {
    pub keep_together: bool,
    pub keep_with_next: bool,
    pub page_break_before: bool,
    pub orphan_lines: usize,
    pub widow_lines: usize,
    pub repeat_header: bool,
    /// 最多拆到多少行（0 = 不限制）
    pub max_split_lines: usize,
}

impl Constraints {
    pub fn split_default() -> Self {
        Self {
            orphan_lines: 2,
            widow_lines: 2,
            ..Self::default()
        }
    }
    pub fn keep_together() -> Self {
        Self {
            keep_together: true,
            ..Self::default()
        }
    }
}
