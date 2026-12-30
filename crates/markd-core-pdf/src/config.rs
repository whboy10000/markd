//! 自研 PDF 导出配置与默认值（导出预设优先于文档 frontmatter，导出面板高于预设）。

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperSize {
    A4,
    A3,
    A5,
    Letter,
    Legal,
}

impl PaperSize {
    pub fn size_pt(self) -> (f32, f32) {
        match self {
            PaperSize::A4 => (595.28, 841.89),
            PaperSize::A3 => (841.89, 1190.55),
            PaperSize::A5 => (419.53, 595.28),
            PaperSize::Letter => (612.0, 792.0),
            PaperSize::Legal => (612.0, 1008.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Default for Margins {
    fn default() -> Self {
        Self {
            top: 54.0,
            right: 54.0,
            bottom: 54.0,
            left: 54.0,
        }
    }
}

/// 背景水印配置（斜向平铺/居中文字，导出时压在正文下方）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatermarkOptions {
    pub enabled: bool,
    pub text: String,
    /// 不透明度 0.01..0.60，默认 0.08。
    pub opacity: f32,
    pub font_size_pt: f32,
    /// 逆时针角度（PDF 坐标系），默认 -30 呈常见斜向水印。
    pub angle_deg: f32,
}

impl Default for WatermarkOptions {
    fn default() -> Self {
        Self {
            enabled: false,
            text: "Markd".to_string(),
            opacity: 0.08,
            font_size_pt: 64.0,
            angle_deg: -30.0,
        }
    }
}

/// 导出面板里的可调项。全部 serde 默认，兼容旧配置。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SelfPdfOptions {
    pub paper: PaperSize,
    pub orientation: Orientation,
    pub margins: Margins,
    /// 是否按主题背景铺色（所见即所得默认开启）。
    pub background: bool,
    pub header: Option<String>,
    pub footer: Option<String>,
    /// 页脚右侧是否显示「第 x / y 页」。
    pub page_numbers: bool,
    /// 背景水印（页眉页脚之外的可选叠加层）。
    pub watermark: WatermarkOptions,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Vec<String>,
    /// 超时（秒）；超时按取消处理。
    pub timeout_secs: u64,
    /// 最大页数保护。
    pub max_pages: usize,
    /// 最大嵌入图片边长（px）。
    pub max_image_px: u32,
    /// 最大嵌入深度（图片 data URI / 嵌套扩展）。
    pub max_embed_depth: usize,
    /// 固定元数据日期（测试用），`None` 用系统时间。
    pub fixed_date: Option<String>,
}

impl Default for SelfPdfOptions {
    fn default() -> Self {
        Self {
            paper: PaperSize::A4,
            orientation: Orientation::Portrait,
            margins: Margins::default(),
            background: true,
            header: None,
            footer: None,
            page_numbers: true,
            watermark: WatermarkOptions::default(),
            title: None,
            author: None,
            subject: None,
            keywords: Vec::new(),
            timeout_secs: 120,
            max_pages: 1000,
            max_image_px: 4096,
            max_embed_depth: 8,
            fixed_date: None,
        }
    }
}

impl SelfPdfOptions {
    pub fn page_size_pt(&self) -> (f32, f32) {
        let (w, h) = self.paper.size_pt();
        match self.orientation {
            Orientation::Portrait => (w, h),
            Orientation::Landscape => (h, w),
        }
    }

    pub fn resolved_title(&self, fallback: &str) -> String {
        self.title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                if fallback.trim().is_empty() {
                    "Markd 文档".to_string()
                } else {
                    fallback.trim().to_string()
                }
            })
    }
}

/// 导出进度（后台线程回传；done/total 为同一阶段内的计数）。
#[derive(Clone, Debug, PartialEq)]
pub struct ExportProgress {
    pub stage: String,
    pub done: usize,
    pub total: usize,
}

impl ExportProgress {
    pub fn ratio(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ExportWarning {
    pub code: String,
    pub message: String,
    pub block: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportReport {
    pub pages: usize,
    pub warnings: Vec<ExportWarning>,
    pub fonts_embedded: usize,
    pub fonts_fallback: usize,
    pub images_embedded: usize,
}
