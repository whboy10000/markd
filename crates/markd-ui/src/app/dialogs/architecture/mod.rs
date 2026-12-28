//! 架构图编辑器：把外壳、Ribbon、图形库、插入交互与文档写回拆成独立模块。
//! 画布与数据模型仍在 `markd-ui-architecture`，本模块只负责应用层交互。

pub(crate) use super::*;

mod app;
mod dialog_annotation;
mod dialog_beautify;
mod dialog_canvas;
mod dialog_chart;
mod dialog_comment;
mod dialog_export;
mod dialog_insert;
mod dialog_jump;
mod dialog_map;
mod dialog_ribbon;
mod dialog_status;
mod dialog_templates;
mod dialog_theme;
mod dialog_timeline;
mod dialog_typography;
mod dialog_vector_text;
mod dialog_vertical_text;
mod icons;
mod ribbon_widgets;
mod shape_icons;
mod shapes;
mod typography_widgets;

#[allow(unused_imports)]
pub(crate) use dialog_annotation::*;
pub(crate) use dialog_beautify::*;
pub(crate) use dialog_canvas::*;
pub(crate) use dialog_comment::*;
pub(crate) use dialog_export::*;
pub(crate) use dialog_jump::*;
pub(crate) use dialog_ribbon::{lighten_scrollbar_bg, validate_network_host};
pub(crate) use dialog_templates::*;
pub(crate) use dialog_theme::*;
pub(crate) use dialog_timeline::*;
pub(crate) use dialog_vector_text::*;
pub(crate) use dialog_vertical_text::*;
pub(crate) use icons::*;
pub(crate) use ribbon_widgets::*;
pub(crate) use shape_icons::*;
pub(crate) use shapes::*;
pub(crate) use typography_widgets::*;

/// 架构图弹窗里没有直接持有 `Theme` 时，从 egui 视觉状态推导当前主题，
/// 供统一拾色器小窗口使用。
pub(crate) fn picker_theme(ui: &egui::Ui) -> Theme {
    Theme::get(if ui.visuals().dark_mode {
        crate::theme::ThemeKind::Dark
    } else {
        crate::theme::ThemeKind::Light
    })
}

/// 右侧抽屉宽度，与思维导图的样式面板同一量级。
const ARCH_DRAWER_W: f32 = 220.0;
/// 画布左侧图形库默认宽度；折叠后只留一条竖向入口。
const ARCH_LIB_W: f32 = 236.0;
/// 图形库可拖动宽度范围。
const ARCH_LIB_W_MIN: f32 = 160.0;
const ARCH_LIB_W_MAX: f32 = 520.0;
/// 图形库与画布之间的拖动分隔条宽度。
const ARCH_LIB_SPLIT_W: f32 = 6.0;
/// 两侧抽屉折叠后的边缘把手宽度。
const ARCH_EDGE_W: f32 = 24.0;
/// 底部状态栏高度；工作区高度要扣掉它，否则会被画布吃光。
const ARCH_STATUS_H: f32 = 28.0;
/// Ribbon 盒子宽高：上区 0.8cm≈30px；下区实测 76px≈3cm，2cm 按比例改为 50px。
const RIBBON_BOX_W: f32 = 50.0;
const RIBBON_GAP: f32 = 2.0;
const RIBBON_ICON_H: f32 = 30.0;
const RIBBON_TEXT_H: f32 = 50.0;
const RIBBON_BOX_H: f32 = RIBBON_ICON_H + RIBBON_TEXT_H;
/// 插入页统一按钮尺寸：2.0cm×2.2cm，沿用 Ribbon 现有的 25px/cm 比例。
const INSERT_BOX_W: f32 = 2.0 * 25.0;
const INSERT_BOX_H: f32 = 2.2 * 25.0;
const INSERT_ICON_SIZE: f32 = 22.0;
const INSERT_FONT_SIZE: f32 = 9.5;
/// 字体与段落组合面板：约 10cm×2cm。
const TYPO_BOX_W: f32 = 356.0;
const TYPO_BOX_H: f32 = 82.0;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShapeTool {
    #[default]
    Rect,
    Ellipse,
    Line,
    Bezier,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ConnectorTool {
    #[default]
    Connector,
    Curved,
    Freeform,
}

/// 四个工具按钮的单选状态：任意时刻只有一个激活，持久高亮供用户识别。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ActiveTool {
    #[default]
    Select,
    Shape,
    Text,
    Connector,
}

#[derive(Clone, Copy)]
pub(crate) enum ToolsAction {
    Select,
    LassoSelect,
    SelectAll,
    SelectAllEdges,
    SelectAllShapes,
    SelectAllText,
    Shape(ShapeTool),
    RepeatShape,
    InsertText,
    TextNoAutoSize,
    TextFitToText,
    ToggleAutoWrap,
    Connector(ConnectorTool),
    ConnectorPoint,
    ToggleRepeatConnector,
    ToggleAutoAvoid,
}

/// 后台图床上传任务：主线程轮询 progress/result，完成后插入网络图片节点。
#[derive(Clone, Debug)]
pub(crate) struct ImageUploadJob {
    pub busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub result: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>,
}

impl ImageUploadJob {
    pub fn take_result(&self) -> Option<Result<String, String>> {
        self.result.lock().ok()?.take()
    }
}

/// 公式弹窗的状态：当前 LaTeX 源码；编辑已有公式节点时带节点 id。
#[derive(Clone, Debug)]
pub(crate) struct LatexDialogState {
    pub source: String,
    pub node: Option<markd_ui_architecture::NodeId>,
}

impl Default for LatexDialogState {
    fn default() -> Self {
        Self {
            source: "E = mc^2".to_string(),
            node: None,
        }
    }
}

/// 图表弹窗状态：新建（node=None）或编辑已有节点。
#[derive(Clone, Debug)]
pub(crate) struct ChartDialogState {
    pub node: Option<markd_ui_architecture::NodeId>,
    pub kind: markd_ui_architecture::ChartKind,
    pub title: String,
    pub data: String,
}

impl ChartDialogState {
    pub fn new(kind: markd_ui_architecture::ChartKind) -> Self {
        Self {
            node: None,
            kind,
            title: kind.default_title().to_string(),
            data: kind.default_data().to_string(),
        }
    }

    pub fn from_node(
        node: markd_ui_architecture::NodeId,
        chart: &markd_ui_architecture::ArchChart,
    ) -> Self {
        Self {
            node: Some(node),
            kind: chart.kind,
            title: chart.title.clone(),
            data: chart.data.clone(),
        }
    }

    pub fn to_chart(&self) -> markd_ui_architecture::ArchChart {
        markd_ui_architecture::ArchChart {
            kind: self.kind,
            title: self.title.clone(),
            data: self.data.clone(),
        }
    }
}
/// 地图选择弹窗状态：新建（node=None）或更换已有地图节点。
#[derive(Clone, Debug)]
pub(crate) struct MapDialogState {
    pub node: Option<markd_ui_architecture::NodeId>,
    pub category: markd_ui_architecture::MapCategory,
    pub selected: Option<String>,
}

impl MapDialogState {
    pub fn new() -> Self {
        Self {
            node: None,
            category: markd_ui_architecture::MapCategory::World,
            selected: Some("world".to_string()),
        }
    }

    pub fn from_node(
        node: markd_ui_architecture::NodeId,
        map: &markd_ui_architecture::ArchMap,
    ) -> Self {
        let mut category = markd_ui_architecture::MapCategory::World;
        for c in markd_ui_architecture::MapCategory::ALL {
            if markd_ui_architecture::map_catalog(c)
                .iter()
                .any(|e| e.id == map.map_id)
            {
                category = c;
                break;
            }
        }
        Self {
            node: Some(node),
            category,
            selected: Some(map.map_id.clone()),
        }
    }
}

impl Default for MapDialogState {
    fn default() -> Self {
        Self::new()
    }
}

/// 插入表格弹窗的状态：用户待确认的行列数。
#[derive(Clone, Copy, Debug)]
pub(crate) struct TableDialogState {
    pub rows: usize,
    pub cols: usize,
}

impl Default for TableDialogState {
    fn default() -> Self {
        Self { rows: 5, cols: 3 }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StyleSwatch {
    fill: egui::Color32,
    stroke: egui::Color32,
    text: egui::Color32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InsertKind {
    BlankPage,
    CodeBlock,
    Latex,
    Link,
    Template,
    Image,
    Chart,
    Note,
    Data,
    Comment,
    Watermark,
    Table,
    Timeline,
    Map,
    VectorText,
    Annotation,
    VerticalText,
}

impl InsertKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::BlankPage => "空白页",
            Self::CodeBlock => "代码块",
            Self::Latex => "LaTeX方程式",
            Self::Link => "链接",
            Self::Template => "模板",
            Self::Image => "图片",
            Self::Chart => "图表",
            Self::Note => "备注",
            Self::Data => "数据属性",
            Self::Comment => "评论",
            Self::Watermark => "水印",
            Self::Table => "表格",
            Self::Timeline => "时间线",
            Self::Map => "地图",
            Self::VectorText => "矢量文本",
            Self::Annotation => "注释",
            Self::VerticalText => "竖排文本",
        }
    }

    #[allow(dead_code)]
    pub(crate) fn all() -> [Self; 17] {
        [
            Self::BlankPage,
            Self::CodeBlock,
            Self::Latex,
            Self::Link,
            Self::Template,
            Self::Image,
            Self::Chart,
            Self::Note,
            Self::Data,
            Self::Comment,
            Self::Watermark,
            Self::Table,
            Self::Timeline,
            Self::Map,
            Self::VectorText,
            Self::Annotation,
            Self::VerticalText,
        ]
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::BlankPage => "页",
            Self::CodeBlock => "</>",
            Self::Latex => "∑",
            Self::Link => "链",
            Self::Template => "模",
            Self::Image => "▧",
            Self::Chart => "▥",
            Self::Note => "▤",
            Self::Data => "数",
            Self::Comment => "评",
            Self::Watermark => "水",
            Self::Table => "▦",
            Self::Timeline => "timeline",
            Self::Map => "地",
            Self::VectorText => "vector-text",
            Self::Annotation => "annotation",
            Self::VerticalText => "vertical-text",
        }
    }

    pub(crate) fn default_text(self) -> &'static str {
        match self {
            Self::BlankPage => "",
            Self::CodeBlock => "fn main() {\n    println!(\"Hello Markd\");\n}",
            Self::Latex => "$$E = mc^2$$",
            Self::Link => "https://example.com",
            Self::Template => "",
            Self::Image => "",
            Self::Chart => "季度营收\nQ1 120\nQ2 180\nQ3 240",
            Self::Note => "在此输入备注内容",
            Self::Data => "owner: team\nenv: prod\nversion: 1",
            Self::Comment => "在此输入评论",
            Self::Watermark => "DRAFT",
            Self::Table => "名称 | 说明 | 状态\n架构图 | 结构化绘图 | 完成\n表格 | 行列数据 | 新增",
            Self::Timeline => "2024 Q1 | 项目启动\n2024 Q2 | 完成架构设计\n2024 Q4 | 发布正式版",
            Self::Map => "华北 | 北京节点\n华东 | 上海节点\n华南 | 广州节点",
            Self::VectorText => "",
            Self::Annotation => "",
            Self::VerticalText => "",
        }
    }
}

fn timeline_source(text: &str) -> String {
    let mut lines = Vec::new();
    let entries: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    for (index, raw) in entries.iter().enumerate() {
        let mut parts = raw.split('|').map(str::trim).filter(|s| !s.is_empty());
        let date = parts.next().unwrap_or("");
        let event = parts.next().unwrap_or("");
        let label = if event.is_empty() {
            date.to_string()
        } else {
            format!("{date}·{event}")
        };
        let label = label.replace(char::is_whitespace, "_");
        let x = 100.0 + index as f32 * 190.0;
        lines.push(format!("@node n{index} {x} 240 160 64 rounded {label}"));
        if index > 0 {
            lines.push(format!("@edge n{} n{index} bezier end -", index - 1));
        }
    }
    lines.join("\n")
}

fn map_source(text: &str) -> String {
    let entries: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if entries.is_empty() {
        return "@node n0 500 300 140 60 rounded 地图".to_string();
    }
    let mut lines = vec!["@node n0 520 320 120 60 rounded 中心".to_string()];
    for (index, raw) in entries.iter().enumerate() {
        let mut parts = raw.split('|').map(str::trim).filter(|s| !s.is_empty());
        let area = parts.next().unwrap_or("区域");
        let detail = parts.next().unwrap_or("");
        let node_label = if detail.is_empty() {
            area.to_string()
        } else {
            format!("{area}·{detail}")
        };
        let node_label = node_label.replace(char::is_whitespace, "_");
        let area_label = area.replace(char::is_whitespace, "_");
        let col = index % 3;
        let row = index / 3;
        let x = 120.0 + col as f32 * 260.0;
        let y = 120.0 + row as f32 * 180.0;
        let node_id = index + 1;
        lines.push(format!(
            "@node n{node_id} {} {} 150 58 rounded {node_label}",
            x + 55.0,
            y + 51.0
        ));
        lines.push(format!(
            "@frame f{index} region {x} {y} 240 150 {area_label}"
        ));
        lines.push(format!("@edge n0 n{node_id} bezier end -"));
    }
    lines.join("\n")
}

fn format_table_text(text: &str) -> String {
    let rows: Vec<Vec<&str>> = text
        .lines()
        .map(|line| line.split('|').map(str::trim).collect())
        .filter(|row: &Vec<&str>| row.iter().any(|cell| !cell.is_empty()))
        .collect();
    if rows.is_empty() {
        return "表格".to_string();
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1);
    let mut out = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let mut cells = row.clone();
        cells.resize(cols, "");
        out.push(cells.join(" | "));
        if index == 0 {
            out.push(vec!["---"; cols].join(" | "));
        }
    }
    out.join("\n")
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShadowPreset {
    color: egui::Color32,
    offset: egui::Vec2,
}

#[derive(Clone, Copy)]
pub(crate) enum StyleAction {
    Preset(usize),
    FillColor(egui::Color32),
    NoFill,
    StrokeColor(egui::Color32),
    NoStroke,
    StrokeWidth(f32),
    Shadow(ShadowPreset),
    NoShadow,
    Eyedropper,
    FillOptions,
    StrokeOptions,
    ShadowOptions,
}

fn rgb(hex: u32) -> egui::Color32 {
    egui::Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

fn rgba(hex: u32, alpha: u8) -> egui::Color32 {
    let c = rgb(hex);
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn theme_colors() -> Vec<egui::Color32> {
    [
        0x111827, 0x374151, 0x6B7280, 0x9CA3AF, 0xD1D5DB, 0xE5E7EB, 0xF3F4F6, 0xFFFFFF, 0x7F1D1D,
        0x991B1B, 0xB91C1C, 0xDC2626, 0xEF4444, 0xF87171, 0xFCA5A5, 0xFEE2E2, 0x7C2D12, 0x9A3412,
        0xC2410C, 0xEA580C, 0xF97316, 0xFB923C, 0xFDBA74, 0xFFEDD5, 0x78350F, 0x92400E, 0xB45309,
        0xD97706, 0xF59E0B, 0xFBBF24, 0xFDE68A, 0xFEF3C7, 0x365314, 0x3F6212, 0x4D7C0F, 0x65A30D,
        0x84CC16, 0xA3E635, 0xBEF264, 0xECFCCB, 0x064E3B, 0x065F46, 0x047857, 0x059669, 0x10B981,
        0x34D399, 0x6EE7B7, 0xA7F3D0, 0x164E63, 0x155E75, 0x0E7490, 0x0891B2, 0x06B6D4, 0x22D3EE,
        0x67E8F9, 0xCFFAFE, 0x1E3A8A, 0x1D4ED8, 0x2563EB, 0x3B82F6, 0x60A5FA, 0x93C5FD, 0xBFDBFE,
        0xDBEAFE, 0x4C1D95, 0x5B21B6, 0x6D28D9, 0x7C3AED, 0x8B5CF6, 0xA78BFA, 0xC4B5FD, 0xEDE9FE,
        0x701A75, 0x86198F, 0x9D174D, 0xBE185D, 0xDB2777, 0xEC4899, 0xF472B6, 0xFBCFE8,
    ]
    .iter()
    .map(|hex| rgb(*hex))
    .collect()
}

fn standard_colors() -> Vec<egui::Color32> {
    [
        0xEF4444, 0xF97316, 0xFACC15, 0x84CC16, 0x22C55E, 0x14B8A6, 0x06B6D4, 0x3B82F6, 0x6366F1,
        0x8B5CF6, 0xA855F7, 0xEC4899,
    ]
    .iter()
    .map(|hex| rgb(*hex))
    .collect()
}

fn shadow_presets() -> Vec<(ShadowPreset, usize)> {
    let mut presets = Vec::new();
    for (dx, dy) in [
        (-6.0, -6.0),
        (0.0, -8.0),
        (6.0, -6.0),
        (-8.0, 0.0),
        (0.0, 0.0),
        (8.0, 0.0),
        (-6.0, 6.0),
        (0.0, 8.0),
        (6.0, 6.0),
    ] {
        presets.push((
            ShadowPreset {
                color: rgba(0x2563EB, 90),
                offset: egui::vec2(dx, dy),
            },
            0,
        ));
    }
    for (dx, dy) in [
        (-3.0, -3.0),
        (0.0, -4.0),
        (3.0, -3.0),
        (-4.0, 0.0),
        (0.0, 0.0),
        (4.0, 0.0),
        (-3.0, 3.0),
        (0.0, 4.0),
        (3.0, 3.0),
    ] {
        presets.push((
            ShadowPreset {
                color: rgba(0x1D4ED8, 120),
                offset: egui::vec2(dx, dy),
            },
            1,
        ));
    }
    for (dx, dy) in [
        (-8.0, -3.0),
        (-4.0, -6.0),
        (0.0, -8.0),
        (4.0, -6.0),
        (8.0, -3.0),
        (-8.0, 3.0),
        (-4.0, 6.0),
        (0.0, 8.0),
        (4.0, 6.0),
    ] {
        presets.push((
            ShadowPreset {
                color: rgba(0x1E3A8A, 80),
                offset: egui::vec2(dx, dy),
            },
            2,
        ));
    }
    presets
}

fn style_presets() -> [StyleSwatch; 32] {
    [
        StyleSwatch {
            fill: rgb(0xFFFFFF),
            stroke: rgb(0x9CA3AF),
            text: rgb(0x111827),
        },
        StyleSwatch {
            fill: rgb(0xEEF2FF),
            stroke: rgb(0x6366F1),
            text: rgb(0x312E81),
        },
        StyleSwatch {
            fill: rgb(0xECFEFF),
            stroke: rgb(0x06B6D4),
            text: rgb(0x164E63),
        },
        StyleSwatch {
            fill: rgb(0xFEF2F2),
            stroke: rgb(0xF87171),
            text: rgb(0x7F1D1D),
        },
        StyleSwatch {
            fill: rgb(0xFFFBEB),
            stroke: rgb(0xF59E0B),
            text: rgb(0x78350F),
        },
        StyleSwatch {
            fill: rgb(0xECFDF5),
            stroke: rgb(0x10B981),
            text: rgb(0x064E3B),
        },
        StyleSwatch {
            fill: rgb(0xFFF7ED),
            stroke: rgb(0xF97316),
            text: rgb(0x7C2D12),
        },
        StyleSwatch {
            fill: rgb(0xF3F4F6),
            stroke: rgb(0x6B7280),
            text: rgb(0x1F2937),
        },
        StyleSwatch {
            fill: rgb(0xF5F3FF),
            stroke: rgb(0x8B5CF6),
            text: rgb(0x4C1D95),
        },
        StyleSwatch {
            fill: rgb(0xEFF6FF),
            stroke: rgb(0x3B82F6),
            text: rgb(0x1E3A8A),
        },
        StyleSwatch {
            fill: rgb(0xFAE8FF),
            stroke: rgb(0xD946EF),
            text: rgb(0x86198F),
        },
        StyleSwatch {
            fill: rgb(0xFFF1F2),
            stroke: rgb(0xFB7185),
            text: rgb(0x881337),
        },
        StyleSwatch {
            fill: rgb(0xFEFCE8),
            stroke: rgb(0xEAB308),
            text: rgb(0x713F12),
        },
        StyleSwatch {
            fill: rgb(0xF0FDF4),
            stroke: rgb(0x22C55E),
            text: rgb(0x14532D),
        },
        StyleSwatch {
            fill: rgb(0xFFF1F5),
            stroke: rgb(0xEC4899),
            text: rgb(0x831843),
        },
        StyleSwatch {
            fill: rgb(0xE2E8F0),
            stroke: rgb(0x475569),
            text: rgb(0x0F172A),
        },
        StyleSwatch {
            fill: rgb(0xEDE9FE),
            stroke: rgb(0xA78BFA),
            text: rgb(0x5B21B6),
        },
        StyleSwatch {
            fill: rgb(0xDBEAFE),
            stroke: rgb(0x2563EB),
            text: rgb(0x1E40AF),
        },
        StyleSwatch {
            fill: rgb(0xCFFAFE),
            stroke: rgb(0x0891B2),
            text: rgb(0x155E75),
        },
        StyleSwatch {
            fill: rgb(0xFECDD3),
            stroke: rgb(0xE11D48),
            text: rgb(0x881337),
        },
        StyleSwatch {
            fill: rgb(0xFEF3C7),
            stroke: rgb(0xD97706),
            text: rgb(0x92400E),
        },
        StyleSwatch {
            fill: rgb(0xD1FAE5),
            stroke: rgb(0x059669),
            text: rgb(0x065F46),
        },
        StyleSwatch {
            fill: rgb(0xFED7AA),
            stroke: rgb(0xEA580C),
            text: rgb(0x9A3412),
        },
        StyleSwatch {
            fill: rgb(0xE2E8F0),
            stroke: rgb(0x334155),
            text: rgb(0x0F172A),
        },
        StyleSwatch {
            fill: rgb(0xFAE8FF),
            stroke: rgb(0xC026D3),
            text: rgb(0x701A75),
        },
        StyleSwatch {
            fill: rgb(0xDBEAFE),
            stroke: rgb(0x1D4ED8),
            text: rgb(0x1E3A8A),
        },
        StyleSwatch {
            fill: rgb(0xCCFBF1),
            stroke: rgb(0x0D9488),
            text: rgb(0x134E4A),
        },
        StyleSwatch {
            fill: rgb(0xFFE4E6),
            stroke: rgb(0xE11D48),
            text: rgb(0x881337),
        },
        StyleSwatch {
            fill: rgb(0xFEF9C3),
            stroke: rgb(0xCA8A04),
            text: rgb(0x713F12),
        },
        StyleSwatch {
            fill: rgb(0xDCFCE7),
            stroke: rgb(0x16A34A),
            text: rgb(0x14532D),
        },
        StyleSwatch {
            fill: rgb(0xFFEDD5),
            stroke: rgb(0xC2410C),
            text: rgb(0x7C2D12),
        },
        StyleSwatch {
            fill: rgb(0xE5E7EB),
            stroke: rgb(0x374151),
            text: rgb(0x111827),
        },
    ]
}

fn paint_style_swatch(
    painter: &egui::Painter,
    rect: egui::Rect,
    preset: StyleSwatch,
    selected: bool,
) {
    painter.rect_filled(rect, 4.0, preset.fill);
    painter.rect_stroke(
        rect.shrink(1.0),
        4.0,
        egui::Stroke::new(if selected { 2.0 } else { 1.0 }, preset.stroke),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Abc",
        egui::FontId::proportional(10.0),
        preset.text,
    );
}

const ARRANGE_BOX_W: f32 = 264.0;
const ARRANGE_BTN_W: f32 = 60.0;
const ARRANGE_BTN_H: f32 = 22.0;
const LOCK_ALL: u32 = 1 << 0;
const LOCK_HEIGHT: u32 = 1 << 1;
const LOCK_WIDTH: u32 = 1 << 2;
const LOCK_ASPECT: u32 = 1 << 3;
const LOCK_X: u32 = 1 << 4;
const LOCK_Y: u32 = 1 << 5;
const LOCK_ROTATION: u32 = 1 << 6;
const LOCK_START: u32 = 1 << 7;
const LOCK_END: u32 = 1 << 8;
/// 「一键锁定」覆盖的全部锁定项（大小 + 位置）。
const LOCK_BASIC_MASK: u32 = LOCK_HEIGHT
    | LOCK_WIDTH
    | LOCK_ASPECT
    | LOCK_X
    | LOCK_Y
    | LOCK_ROTATION
    | LOCK_START
    | LOCK_END;

/// 架构图世界坐标换算：沿用 25px/cm（代码节点 5cm = 125px）的约定，即 2.5px/mm。
pub(crate) const ARCH_PX_PER_MM: f32 = 2.5;

/// 世界坐标（px）换算成「大小」菜单当前显示单位。
pub(crate) fn arch_px_to_unit(px: f32, unit: u8) -> f32 {
    match unit {
        0 => px / ARCH_PX_PER_MM,
        1 => px / (ARCH_PX_PER_MM * 10.0),
        _ => px,
    }
}

/// 「大小」菜单当前单位换算回世界坐标（px）。
pub(crate) fn arch_unit_to_px(value: f32, unit: u8) -> f32 {
    match unit {
        0 => value * ARCH_PX_PER_MM,
        1 => value * ARCH_PX_PER_MM * 10.0,
        _ => value,
    }
}

/// 「大小」菜单数值框的单位后缀。
pub(crate) fn arch_unit_suffix(unit: u8) -> &'static str {
    match unit {
        0 => " mm",
        1 => " cm",
        _ => " px",
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ArrangeAction {
    ZOrder(markd_ui_architecture::ZOrderMove),
    Group,
    Ungroup,
    FlipH,
    FlipV,
    /// 按角度增量旋转（单位：度，顺时针为正）。
    Rotate(f32),
    /// 旋转到指定绝对角度（单位：度，0~360）。
    RotateTo(f32),
    /// 回正到 0°。
    RotateReset,
    /// 自动吸附到最近的 90°（0/90/180/270）。
    RotateAuto,
    Align(markd_ui_architecture::AlignMode),
    Distribute(markd_ui_architecture::DistributeMode, bool),
    /// 设定选中节点间距：数值单位为毫米，bool=true 表示沿 X 轴（水平间距）。
    Spacing(f32, bool),
    /// 设置宽/高（px）：(数值, 是否改宽, 是否锁定纵横比)。
    Size(f32, bool, bool),
    /// 设置 X/Y 位置（px）：(数值, 是否改 X)。
    Position(f32, bool),
    EqualSize(u8),
    /// 切换「大小」视图单位（0 毫米 / 1 厘米 / 2 像素）。
    SetSizeViewUnit(u8),
    /// 切换「大小」精确度（0 / 0.0 / 0.00）。
    SetSizeViewPrecision(u8),
    /// 设置是否记住视图选择。
    SetSizeRemember(bool),
    /// 切换宽高纵横比锁定。
    ToggleSizeAspect,
    Lock(u32, bool),
    /// 替换为基本图形：形状 + 可选参数化图形（平行四边形/梯形/双线框/圆环等）
    /// + 可选圆角半径 + 是否把节点调整为正方形（正方形/圆形/圆角正方形）。
    ReplaceShape {
        shape: markd_ui_architecture::NodeShape,
        glyph: Option<markd_ui_architecture::ShapeGlyph>,
        corner_radius: Option<f32>,
        square: bool,
    },
}

const QUICK_BOX_W: f32 = 136.0;
const QUICK_BOX_ITEM: f32 = 24.0;
const QUICK_BOX_GAP: f32 = 6.0;
/// 选择/形状/文本/连接线四宫格下拉盒子。
const TOOLS_BOX_W: f32 = 164.0;
const TOOLS_BTN_W: f32 = 70.0;
const TOOLS_BTN_H: f32 = 24.0;
/// 样式预设盒子：一行预设 + 下拉网格。
const STYLE_BOX_W: f32 = 300.0;
const STYLE_SWATCH_W: f32 = 18.0;
const STYLE_SWATCH_H: f32 = 24.0;
const STYLE_SWATCH_GAP: f32 = 4.0;
/// 字体段落面板里小按钮的底色与悬浮/激活色。
const TYPO_TILE_BG: egui::Color32 = egui::Color32::TRANSPARENT;
const TYPO_TILE_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0xEE, 0xF0, 0xF7);
const TYPO_FAMILY_BG: egui::Color32 = egui::Color32::from_rgb(0xFC, 0xFC, 0xFC);
const TYPO_ALIGN_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0xE9, 0xE9, 0xE9);
const TYPO_FAMILY_W: f32 = 148.0;
#[derive(Clone, Copy)]
pub(crate) enum QuickAction {
    Undo,
    Redo,
    Copy,
    Paste,
    FormatPainter,
    Cut,
    Delete,
    BlankPage,
}

impl QuickAction {
    fn label(self) -> &'static str {
        match self {
            Self::Undo => "撤销",
            Self::Redo => "重做",
            Self::Copy => "复制",
            Self::Paste => "粘贴",
            Self::FormatPainter => "格式刷",
            Self::Cut => "剪切",
            Self::Delete => "删除节点",
            Self::BlankPage => "空白页",
        }
    }
}

fn remember_color(recent: &mut Vec<egui::Color32>, color: egui::Color32) {
    recent.retain(|c| *c != color);
    recent.insert(0, color);
    recent.truncate(5);
}
