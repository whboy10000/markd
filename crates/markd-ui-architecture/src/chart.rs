//! 架构图节点里的原生图表：数据模型、文本数据解析、以及把图表展开成 egui 绘制图元。
//!
//! 图表采用纯 Rust 原生绘制（与 egui 渲染管线一致，不引入 JS / WebView）：
//! 画布与 SVG 导出共用同一份 [`ChartShape`] 列表，保证所见即所得。
//! 支持 21 种类型：基础 12 种（折线图、柱状图、饼状图、散点图、K线图、雷达图、
//! 盒须图、热力图、旭日图、桑基图、漏斗图、瀑布图）+ 金融级 9 种（OHLC、Heikin-Ashi、
//! Renko 砖形图、分时面积图、成交量、MACD、RSI、布林带、均线系统）。

use crate::ArchitectureStyle;
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, pos2, vec2};
use std::f64::consts::TAU;

/// 图表类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartKind {
    Line,
    Bar,
    Pie,
    Scatter,
    Candlestick,
    Radar,
    BoxPlot,
    Heatmap,
    Sunburst,
    Sankey,
    Funnel,
    Waterfall,
    Ohlc,
    HeikinAshi,
    Renko,
    Area,
    Volume,
    Macd,
    Rsi,
    Bollinger,
    Ma,
}

impl ChartKind {
    pub const ALL: [ChartKind; 21] = [
        ChartKind::Line,
        ChartKind::Bar,
        ChartKind::Pie,
        ChartKind::Scatter,
        ChartKind::Candlestick,
        ChartKind::Radar,
        ChartKind::BoxPlot,
        ChartKind::Heatmap,
        ChartKind::Sunburst,
        ChartKind::Sankey,
        ChartKind::Funnel,
        ChartKind::Waterfall,
        ChartKind::Ohlc,
        ChartKind::HeikinAshi,
        ChartKind::Renko,
        ChartKind::Area,
        ChartKind::Volume,
        ChartKind::Macd,
        ChartKind::Rsi,
        ChartKind::Bollinger,
        ChartKind::Ma,
    ];

    /// 金融级常用图表（egui-charts 风格方案）：用于「金融图表」模板弹窗。
    pub const FINANCIAL: [ChartKind; 10] = [
        ChartKind::Candlestick,
        ChartKind::Ohlc,
        ChartKind::HeikinAshi,
        ChartKind::Renko,
        ChartKind::Area,
        ChartKind::Volume,
        ChartKind::Macd,
        ChartKind::Rsi,
        ChartKind::Bollinger,
        ChartKind::Ma,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "折线图",
            Self::Bar => "柱状图",
            Self::Pie => "饼状图",
            Self::Scatter => "散点图",
            Self::Candlestick => "K线图",
            Self::Radar => "雷达图",
            Self::BoxPlot => "盒须图",
            Self::Heatmap => "热力图",
            Self::Sunburst => "旭日图",
            Self::Sankey => "桑基图",
            Self::Funnel => "漏斗图",
            Self::Waterfall => "瀑布图",
            Self::Ohlc => "OHLC图",
            Self::HeikinAshi => "Heikin-Ashi",
            Self::Renko => "Renko砖形图",
            Self::Area => "分时面积图",
            Self::Volume => "成交量图",
            Self::Macd => "MACD指标",
            Self::Rsi => "RSI指标",
            Self::Bollinger => "布林带",
            Self::Ma => "均线图",
        }
    }

    /// 源码里的稳定标识（`@chart n0 bar`）。
    pub fn token(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Bar => "bar",
            Self::Pie => "pie",
            Self::Scatter => "scatter",
            Self::Candlestick => "candlestick",
            Self::Radar => "radar",
            Self::BoxPlot => "box",
            Self::Heatmap => "heatmap",
            Self::Sunburst => "sunburst",
            Self::Sankey => "sankey",
            Self::Funnel => "funnel",
            Self::Waterfall => "waterfall",
            Self::Ohlc => "ohlc",
            Self::HeikinAshi => "heikin_ashi",
            Self::Renko => "renko",
            Self::Area => "area",
            Self::Volume => "volume",
            Self::Macd => "macd",
            Self::Rsi => "rsi",
            Self::Bollinger => "bollinger",
            Self::Ma => "ma",
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.token() == token)
    }

    pub fn default_title(self) -> &'static str {
        match self {
            Self::Line => "月度趋势",
            Self::Bar => "季度营收",
            Self::Pie => "占比分布",
            Self::Scatter => "相关性分析",
            Self::Candlestick => "K线走势",
            Self::Radar => "能力对比",
            Self::BoxPlot => "分布对比",
            Self::Heatmap => "访问热力",
            Self::Sunburst => "组织构成",
            Self::Sankey => "流量去向",
            Self::Funnel => "转化漏斗",
            Self::Waterfall => "营收变化",
            Self::Ohlc => "OHLC 走势",
            Self::HeikinAshi => "平均K线",
            Self::Renko => "砖形图",
            Self::Area => "分时走势",
            Self::Volume => "成交量",
            Self::Macd => "MACD (12,26,9)",
            Self::Rsi => "RSI (14)",
            Self::Bollinger => "布林带 (20,2)",
            Self::Ma => "均线系统 (5,10,20)",
        }
    }

    pub fn default_data(self) -> &'static str {
        match self {
            Self::Line => {
                "月份, 系列1, 系列2\n1月, 120, 80\n2月, 180, 95\n3月, 150, 110\n4月, 210, 130\n5月, 260, 140"
            }
            Self::Bar => "季度, 营收, 成本\nQ1, 120, 80\nQ2, 180, 95\nQ3, 150, 110\nQ4, 240, 140",
            Self::Pie => "产品A, 35\n产品B, 25\n产品C, 20\n产品D, 20",
            Self::Scatter => "12, 18, 组A\n20, 28, 组A\n15, 24, 组B\n28, 36, 组B",
            Self::Candlestick => {
                "1月, 100, 112, 96, 108\n2月, 108, 120, 102, 115\n3月, 115, 118, 104, 107\n4月, 107, 122, 105, 120\n5月, 120, 128, 114, 117"
            }
            Self::Radar => {
                "维度, 速度, 力量, 耐力, 技巧\n方案A, 80, 65, 90, 70\n方案B, 65, 85, 60, 80"
            }
            Self::BoxPlot => {
                "A组, 12, 18, 20, 25, 30\nB组, 8, 15, 22, 28, 36\nC组, 16, 20, 24, 27, 32"
            }
            Self::Heatmap => {
                "时间, 周一, 周二, 周三, 周四, 周五\n上午, 12, 18, 25, 22, 30\n下午, 20, 28, 35, 30, 42\n晚上, 8, 12, 15, 18, 20"
            }
            Self::Sunburst => {
                "产品/硬件, 35\n产品/软件, 25\n产品/服务, 15\n运营/市场, 12\n运营/客服, 13"
            }
            Self::Sankey => {
                "搜索, 首页, 40\n直接访问, 首页, 25\n首页, 商品页, 35\n首页, 活动页, 20\n商品页, 下单, 22\n活动页, 下单, 12"
            }
            Self::Funnel => "访问, 1000\n注册, 620\n试用, 340\n付费, 180",
            Self::Waterfall => "期初, 120\n新增, 45\n续费, 30\n流失, -25\n退款, -12\n合计, 0",
            Self::Ohlc | Self::HeikinAshi => FIN_OHLC_DATA,
            Self::Renko => FIN_CLOSE_DATA,
            Self::Area => FIN_AREA_DATA,
            Self::Volume => FIN_VOLUME_DATA,
            Self::Macd | Self::Rsi | Self::Bollinger | Self::Ma => FIN_CLOSE_DATA,
        }
    }

    /// 数据格式说明（弹窗里作为提示显示）。
    pub fn data_hint(self) -> &'static str {
        match self {
            Self::Line | Self::Bar => {
                "每行：标签, 数值1, 数值2…\n首行可写表头：标签, 系列名1, 系列名2…\n例：\nQ1, 120, 80"
            }
            Self::Pie => "每行：名称, 数值\n例：\n产品A, 35",
            Self::Scatter => "每行：x, y 或 x, y, 分组\n例：\n12, 18, 组A",
            Self::Candlestick => "每行：日期, 开盘, 最高, 最低, 收盘\n也可省去日期，只写 4 个数字",
            Self::Radar => "首行：维度名1, 维度名2…（首格可留空）\n其余行：系列名, 数值1, 数值2…",
            Self::BoxPlot => {
                "每行：组名, 最小值, Q1, 中位数, Q3, 最大值\n（超过 5 个数字时按原始数据自动计算四分位）"
            }
            Self::Heatmap => "首行：列名1, 列名2…（首格可留空）\n其余行：行名, 数值1, 数值2…",
            Self::Sunburst => "每行：层级路径（用 / 分隔）, 数值\n例：\n产品/硬件, 35",
            Self::Sankey => "每行：来源, 目标, 数值\n例：\n搜索, 首页, 40",
            Self::Funnel => "每行：阶段, 数值\n例：\n访问, 1000",
            Self::Waterfall => {
                "每行：项目, 增减值（正负皆可）\n标签为「合计 / 总计 / Total」的行显示累计总量"
            }
            Self::Ohlc | Self::HeikinAshi => {
                "每行：日期, 开盘, 最高, 最低, 收盘\n也可省去日期，只写 4 个数字"
            }
            Self::Renko => "每行：日期, 收盘价\n砖块大小按数据波动自动计算",
            Self::Area => "每行：时间, 数值\n例：\n09:30, 102.5",
            Self::Volume => "每行：日期, 收盘, 成交量\n例：\n1/02, 102.5, 12000",
            Self::Macd => "每行：日期, 收盘价\n自动计算 EMA12/EMA26、DIF、DEA 与柱状图",
            Self::Rsi => "每行：日期, 收盘价\n自动计算 14 日 RSI 并标注超买/超卖线",
            Self::Bollinger => "每行：日期, 收盘价\n自动计算 20 日均线与 ±2 倍标准差轨道",
            Self::Ma => "每行：日期, 收盘价\n自动计算 MA5 / MA10 / MA20 均线",
        }
    }
}

const FIN_OHLC_DATA: &str = "1/02, 100.0, 104.2, 98.6, 102.5\n1/03, 102.5, 105.8, 101.1, 104.6\n1/04, 104.6, 106.1, 100.8, 101.9\n1/05, 101.9, 103.4, 99.2, 100.3\n1/06, 100.3, 104.0, 99.8, 103.2\n1/07, 103.2, 108.5, 102.7, 107.4\n1/08, 107.4, 110.2, 106.1, 109.3\n1/09, 109.3, 111.0, 105.6, 106.8\n1/10, 106.8, 108.1, 104.0, 105.2\n1/11, 105.2, 109.6, 104.5, 108.7\n1/12, 108.7, 112.4, 108.0, 111.5\n1/13, 111.5, 113.8, 109.2, 110.1\n1/14, 110.1, 111.4, 106.9, 108.0\n1/15, 108.0, 112.0, 107.2, 111.2\n1/16, 111.2, 115.5, 110.6, 114.6\n1/17, 114.6, 116.2, 112.0, 112.8\n1/18, 112.8, 114.1, 109.7, 110.5\n1/19, 110.5, 113.9, 109.9, 113.2\n1/20, 113.2, 117.6, 112.4, 116.8\n1/21, 116.8, 118.4, 114.2, 115.0\n1/22, 115.0, 116.5, 111.8, 112.6\n1/23, 112.6, 115.8, 112.0, 115.1\n1/24, 115.1, 119.2, 114.5, 118.4\n1/25, 118.4, 120.0, 116.0, 116.9";
const FIN_CLOSE_DATA: &str = "1/02, 102.5\n1/03, 104.6\n1/04, 101.9\n1/05, 100.3\n1/06, 103.2\n1/07, 107.4\n1/08, 109.3\n1/09, 106.8\n1/10, 105.2\n1/11, 108.7\n1/12, 111.5\n1/13, 110.1\n1/14, 108.0\n1/15, 111.2\n1/16, 114.6\n1/17, 112.8\n1/18, 110.5\n1/19, 113.2\n1/20, 116.8\n1/21, 115.0\n1/22, 112.6\n1/23, 115.1\n1/24, 118.4\n1/25, 116.9";
const FIN_VOLUME_DATA: &str = "1/02, 102.5, 12400\n1/03, 104.6, 15800\n1/04, 101.9, 18200\n1/05, 100.3, 14600\n1/06, 103.2, 13900\n1/07, 107.4, 22600\n1/08, 109.3, 25100\n1/09, 106.8, 19800\n1/10, 105.2, 14200\n1/11, 108.7, 17600\n1/12, 111.5, 23800\n1/13, 110.1, 16400\n1/14, 108.0, 15300\n1/15, 111.2, 19200\n1/16, 114.6, 27500\n1/17, 112.8, 20100\n1/18, 110.5, 16800\n1/19, 113.2, 18700\n1/20, 116.8, 29400\n1/21, 115.0, 21900\n1/22, 112.6, 17300\n1/23, 115.1, 19600\n1/24, 118.4, 31200\n1/25, 116.9, 23300";
const FIN_AREA_DATA: &str = "09:30, 100.2\n09:45, 101.6\n10:00, 100.8\n10:15, 102.4\n10:30, 103.9\n10:45, 103.1\n11:00, 104.8\n11:15, 105.6\n11:30, 104.2\n13:00, 105.1\n13:15, 106.7\n13:30, 106.0\n13:45, 107.8\n14:00, 108.5\n14:15, 107.4\n14:30, 109.2\n14:45, 110.4\n15:00, 109.8";

/// 金融图表模板：名称、说明与默认数据都来自对应的 [`ChartKind`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChartTemplate {
    pub kind: ChartKind,
    pub name: &'static str,
    pub summary: &'static str,
}

impl ChartTemplate {
    pub fn chart(&self) -> ArchChart {
        ArchChart::new(self.kind)
    }
}

/// 金融级方案（egui-charts 路线）的常用图表模板。
pub const FINANCIAL_TEMPLATES: [ChartTemplate; 10] = [
    ChartTemplate {
        kind: ChartKind::Candlestick,
        name: "K线图",
        summary: "红涨绿跌蜡烛图，展示开盘、最高、最低、收盘",
    },
    ChartTemplate {
        kind: ChartKind::Ohlc,
        name: "OHLC 柱",
        summary: "美股常用 OHLC 美国线，竖线加开收横杠",
    },
    ChartTemplate {
        kind: ChartKind::HeikinAshi,
        name: "Heikin-Ashi",
        summary: "平均 K 线，过滤噪音、趋势更平滑",
    },
    ChartTemplate {
        kind: ChartKind::Renko,
        name: "Renko 砖形图",
        summary: "只看价格变动的砖块，忽略时间与噪音",
    },
    ChartTemplate {
        kind: ChartKind::Area,
        name: "分时面积图",
        summary: "分时走势折线搭配渐变面积填充",
    },
    ChartTemplate {
        kind: ChartKind::Volume,
        name: "成交量图",
        summary: "红绿成交量柱，反映涨跌放量缩量",
    },
    ChartTemplate {
        kind: ChartKind::Macd,
        name: "MACD 指标",
        summary: "DIF / DEA 双线 + 红绿动能柱",
    },
    ChartTemplate {
        kind: ChartKind::Rsi,
        name: "RSI 指标",
        summary: "14 日相对强弱，标注 70 超买 / 30 超卖",
    },
    ChartTemplate {
        kind: ChartKind::Bollinger,
        name: "布林带",
        summary: "20 日均线 + ±2 倍标准差上下轨",
    },
    ChartTemplate {
        kind: ChartKind::Ma,
        name: "均线系统",
        summary: "收盘价叠加 MA5 / MA10 / MA20 三线",
    },
];

/// 架构图节点上挂的图表：类型 + 标题 + 用户输入的表格化文本数据。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchChart {
    pub kind: ChartKind,
    pub title: String,
    pub data: String,
}

impl ArchChart {
    pub fn new(kind: ChartKind) -> Self {
        Self {
            kind,
            title: kind.default_title().to_string(),
            data: kind.default_data().to_string(),
        }
    }

    pub fn with_data(kind: ChartKind, title: impl Into<String>, data: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            data: data.into(),
        }
    }
}

/// 与 egui 无关的中间绘制图元，画布与 SVG 导出共用。
#[derive(Clone, Debug)]
pub enum ChartShape {
    Rect {
        rect: Rect,
        radius: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    },
    /// 凸多边形（饼图扇区、桑基图带子、雷达多边形等都由保证凸性的子块组成）。
    Polygon {
        points: Vec<Pos2>,
        fill: Color32,
        stroke: Option<(f32, Color32)>,
    },
    Polyline {
        points: Vec<Pos2>,
        stroke: (f32, Color32),
    },
    /// 纯色填充三角形网格（每 3 个点一个三角形）：绕开 egui 路径羽化，
    /// 用于地图这类三角形数量多、含大量细长三角形的填充。
    FilledMesh { points: Vec<Pos2>, fill: Color32 },
    Circle {
        center: Pos2,
        radius: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    },
    Text {
        pos: Pos2,
        text: String,
        size: f32,
        color: Color32,
        align: Align2,
    },
}

impl ChartShape {
    /// 在画布上绘制一个图元。
    pub fn paint(&self, painter: &egui::Painter) {
        match self {
            ChartShape::Rect {
                rect,
                radius,
                fill,
                stroke,
            } => {
                if let Some(fill) = fill {
                    painter.rect_filled(*rect, *radius, *fill);
                }
                if let Some((w, color)) = stroke {
                    painter.rect_stroke(
                        *rect,
                        *radius,
                        Stroke::new(*w, *color),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            ChartShape::Polygon {
                points,
                fill,
                stroke,
            } => {
                if points.len() >= 3 {
                    painter.add(egui::Shape::convex_polygon(
                        points.clone(),
                        *fill,
                        stroke
                            .map(|(w, c)| Stroke::new(w, c))
                            .unwrap_or(Stroke::NONE),
                    ));
                }
            }
            ChartShape::Polyline { points, stroke } => {
                if points.len() >= 2 {
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(stroke.0, stroke.1),
                    ));
                }
            }
            ChartShape::FilledMesh { points, fill } => {
                if points.len() >= 3 {
                    let mut mesh = egui::epaint::Mesh::default();
                    mesh.vertices.reserve(points.len());
                    mesh.indices.reserve(points.len());
                    for (i, p) in points.iter().enumerate() {
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: *p,
                            uv: pos2(0.0, 0.0),
                            color: *fill,
                        });
                        mesh.indices.push(i as u32);
                    }
                    painter.add(egui::Shape::Mesh(mesh.into()));
                }
            }
            ChartShape::Circle {
                center,
                radius,
                fill,
                stroke,
            } => {
                if let Some(fill) = fill {
                    painter.circle_filled(*center, *radius, *fill);
                }
                if let Some((w, color)) = stroke {
                    painter.circle_stroke(*center, *radius, Stroke::new(*w, *color));
                }
            }
            ChartShape::Text {
                pos,
                text,
                size,
                color,
                align,
            } => {
                painter.text(
                    *pos,
                    *align,
                    text,
                    FontId::proportional((*size).max(4.0)),
                    *color,
                );
            }
        }
    }
}

/// 图表卡片的背景色：浅色主题用白色，深色主题用比画布略亮的深色。
pub fn chart_surface(style: &ArchitectureStyle) -> Color32 {
    let bg = style.background;
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if lum < 128.0 {
        mix(bg, Color32::WHITE, 0.10)
    } else {
        Color32::WHITE
    }
}

// ---------------------------------------------------------------------------
// 绘制入口
// ---------------------------------------------------------------------------

/// 把图表展开成一组图元。`rect` 是节点在目标坐标系里的矩形（画布屏幕坐标或导出世界坐标），
/// `zoom` 用于按缩放比例调整字号与间距（导出时传 1.0）。
pub fn chart_shapes(
    chart: &ArchChart,
    rect: Rect,
    style: &ArchitectureStyle,
    zoom: f32,
) -> Vec<ChartShape> {
    let mut shapes = Vec::new();
    let z = zoom.clamp(0.35, 2.5);
    let pad = 10.0 * z;
    let inner = rect.shrink(pad);
    if inner.width() < 30.0 || inner.height() < 20.0 {
        return shapes;
    }
    let mut content = inner;
    let title = chart.title.trim();
    if !title.is_empty() {
        let title_size = 14.0 * z;
        shapes.push(ChartShape::Text {
            pos: pos2(inner.center().x, inner.top() + title_size * 0.55),
            text: title.to_string(),
            size: title_size,
            color: style.text,
            align: Align2::CENTER_CENTER,
        });
        content = Rect::from_min_max(
            pos2(inner.left(), inner.top() + title_size * 1.65),
            inner.max,
        );
    }
    if content.width() < 24.0 || content.height() < 16.0 {
        return shapes;
    }
    let mut ctx = DrawCtx {
        content,
        style,
        z,
        shapes: &mut shapes,
    };
    match chart.kind {
        ChartKind::Line => draw_line(&mut ctx, &chart.data),
        ChartKind::Bar => draw_bar(&mut ctx, &chart.data),
        ChartKind::Pie => draw_pie(&mut ctx, &chart.data),
        ChartKind::Scatter => draw_scatter(&mut ctx, &chart.data),
        ChartKind::Candlestick => draw_candlestick(&mut ctx, &chart.data),
        ChartKind::Radar => draw_radar(&mut ctx, &chart.data),
        ChartKind::BoxPlot => draw_box_plot(&mut ctx, &chart.data),
        ChartKind::Heatmap => draw_heatmap(&mut ctx, &chart.data),
        ChartKind::Sunburst => draw_sunburst(&mut ctx, &chart.data),
        ChartKind::Sankey => draw_sankey(&mut ctx, &chart.data),
        ChartKind::Funnel => draw_funnel(&mut ctx, &chart.data),
        ChartKind::Waterfall => draw_waterfall(&mut ctx, &chart.data),
        ChartKind::Ohlc => draw_ohlc(&mut ctx, &chart.data),
        ChartKind::HeikinAshi => draw_heikin_ashi(&mut ctx, &chart.data),
        ChartKind::Renko => draw_renko(&mut ctx, &chart.data),
        ChartKind::Area => draw_area(&mut ctx, &chart.data),
        ChartKind::Volume => draw_volume(&mut ctx, &chart.data),
        ChartKind::Macd => draw_macd(&mut ctx, &chart.data),
        ChartKind::Rsi => draw_rsi(&mut ctx, &chart.data),
        ChartKind::Bollinger => draw_bollinger(&mut ctx, &chart.data),
        ChartKind::Ma => draw_ma(&mut ctx, &chart.data),
    }
    shapes
}

struct DrawCtx<'a> {
    content: Rect,
    style: &'a ArchitectureStyle,
    z: f32,
    shapes: &'a mut Vec<ChartShape>,
}

impl DrawCtx<'_> {
    fn text(
        &mut self,
        pos: Pos2,
        text: impl Into<String>,
        size: f32,
        color: Color32,
        align: Align2,
    ) {
        self.shapes.push(ChartShape::Text {
            pos,
            text: text.into(),
            size,
            color,
            align,
        });
    }

    fn polygon(&mut self, points: Vec<Pos2>, fill: Color32, stroke: Option<(f32, Color32)>) {
        self.shapes.push(ChartShape::Polygon {
            points,
            fill,
            stroke,
        });
    }

    fn line(&mut self, points: Vec<Pos2>, width: f32, color: Color32) {
        self.shapes.push(ChartShape::Polyline {
            points,
            stroke: (width, color),
        });
    }

    fn rect(
        &mut self,
        rect: Rect,
        radius: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    ) {
        self.shapes.push(ChartShape::Rect {
            rect,
            radius,
            fill,
            stroke,
        });
    }

    fn circle(
        &mut self,
        center: Pos2,
        radius: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    ) {
        self.shapes.push(ChartShape::Circle {
            center,
            radius,
            fill,
            stroke,
        });
    }

    fn message(&mut self, text: &str) {
        let color = self.style.text.gamma_multiply(0.65);
        let pos = self.content.center();
        let size = 11.0 * self.z;
        // 过长的报错只显示第一行，避免溢出节点。
        let line = text.lines().next().unwrap_or(text);
        self.text(pos, line, size, color, Align2::CENTER_CENTER);
    }

    fn font_small(&self) -> f32 {
        (9.0 * self.z).max(5.0)
    }

    fn font_axis(&self) -> f32 {
        (8.5 * self.z).max(5.0)
    }

    fn plot_margins(&self) -> (f32, f32, f32, f32) {
        (36.0 * self.z, 8.0 * self.z, 6.0 * self.z, 20.0 * self.z)
    }
}

// ---------------------------------------------------------------------------
// 配色与通用绘图工具
// ---------------------------------------------------------------------------

const PALETTE: [Color32; 10] = [
    Color32::from_rgb(0x4E, 0x79, 0xA7),
    Color32::from_rgb(0xF2, 0x8E, 0x2B),
    Color32::from_rgb(0xE1, 0x57, 0x59),
    Color32::from_rgb(0x76, 0xB7, 0xB2),
    Color32::from_rgb(0x59, 0xA1, 0x4F),
    Color32::from_rgb(0xED, 0xC9, 0x48),
    Color32::from_rgb(0xB0, 0x7A, 0xA1),
    Color32::from_rgb(0xFF, 0x9D, 0xA7),
    Color32::from_rgb(0x9C, 0x75, 0x5F),
    Color32::from_rgb(0x9E, 0x9E, 0x9E),
];

const UP_COLOR: Color32 = Color32::from_rgb(0xE0, 0x4F, 0x4F);
const DOWN_COLOR: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x5B);
const TOTAL_COLOR: Color32 = Color32::from_rgb(0x4E, 0x79, 0xA7);

fn palette_color(i: usize) -> Color32 {
    PALETTE[i % PALETTE.len()]
}

fn with_alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

fn shade(color: Color32, t: f32) -> Color32 {
    if t >= 0.0 {
        mix(color, Color32::WHITE, t)
    } else {
        mix(color, Color32::BLACK, -t)
    }
}

fn luminance(color: Color32) -> f32 {
    (0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32) / 255.0
}

fn text_on(color: Color32) -> Color32 {
    if luminance(color) > 0.62 {
        Color32::from_rgb(30, 41, 59)
    } else {
        Color32::WHITE
    }
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    if v.abs() >= 1000.0 || (v - v.round()).abs() < 1e-6 {
        format!("{v:.0}")
    } else if v.abs() >= 1.0 {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn nice_range(min: f64, max: f64) -> (f64, f64) {
    let mut lo = min;
    let mut hi = max;
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
    }
    if hi < lo {
        std::mem::swap(&mut lo, &mut hi);
    }
    if (hi - lo).abs() < 1e-9 {
        let pad = hi.abs().max(1.0) * 0.2;
        return (lo - pad, hi + pad);
    }
    let pad = (hi - lo) * 0.08;
    (lo - pad, hi + pad)
}

fn y_of(plot: Rect, v: f64, lo: f64, hi: f64) -> f32 {
    let span = (hi - lo).max(1e-9);
    let t = ((v - lo) / span).clamp(-0.5, 1.5);
    plot.bottom() - t as f32 * plot.height()
}

/// 画横向网格线 + 左侧刻度文字，返回绘图区（已扣除边距）。
fn draw_axes(ctx: &mut DrawCtx, lo: f64, hi: f64, margins: (f32, f32, f32, f32)) -> Rect {
    let plot = Rect::from_min_max(
        pos2(
            ctx.content.left() + margins.0,
            ctx.content.top() + margins.2,
        ),
        pos2(
            ctx.content.right() - margins.1,
            ctx.content.bottom() - margins.3,
        ),
    );
    let grid = ctx.style.text.gamma_multiply(0.16);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    let axis_size = ctx.font_axis();
    for i in 0..=4 {
        let t = i as f64 / 4.0;
        let v = lo + (hi - lo) * t;
        let y = y_of(plot, v, lo, hi);
        ctx.line(vec![pos2(plot.left(), y), pos2(plot.right(), y)], 1.0, grid);
        ctx.text(
            pos2(plot.left() - 4.0 * ctx.z, y),
            fmt_num(v),
            axis_size,
            axis_color,
            Align2::RIGHT_CENTER,
        );
    }
    // 坐标轴
    ctx.line(
        vec![
            pos2(plot.left(), plot.top()),
            pos2(plot.left(), plot.bottom()),
            pos2(plot.right(), plot.bottom()),
        ],
        1.0,
        axis_color,
    );
    plot
}

fn x_label_step(n: usize, width: f32, z: f32) -> usize {
    let max_labels = (width / (34.0 * z)).max(1.0) as usize;
    n.div_ceil(max_labels.max(1)).max(1)
}

fn draw_legend(ctx: &mut DrawCtx, names: &[String], top: f32) -> f32 {
    if names.len() <= 1 {
        return 0.0;
    }
    let size = ctx.font_small();
    let mut x = ctx.content.left() + 2.0 * ctx.z;
    let y = top;
    for (i, name) in names.iter().enumerate() {
        let sw = 7.0 * ctx.z;
        let w = sw + 4.0 * ctx.z + name.chars().count() as f32 * size * 0.95 + 8.0 * ctx.z;
        if x + w > ctx.content.right() {
            break;
        }
        ctx.rect(
            Rect::from_min_size(pos2(x, y - sw * 0.5), vec2(sw, sw)),
            1.5,
            Some(palette_color(i)),
            None,
        );
        ctx.text(
            pos2(x + sw + 3.0 * ctx.z, y),
            name.clone(),
            size,
            ctx.style.text,
            Align2::LEFT_CENTER,
        );
        x += w;
    }
    14.0 * ctx.z
}

// ---------------------------------------------------------------------------
// 数据解析
// ---------------------------------------------------------------------------

fn split_cells(line: &str) -> Vec<String> {
    line.split(|c| matches!(c, ',' | '，' | '\t' | ';' | '；'))
        .map(|s| s.trim().to_string())
        .collect()
}

fn parse_rows(data: &str) -> Vec<Vec<String>> {
    data.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(split_cells)
        .filter(|cells| cells.iter().any(|c| !c.is_empty()))
        .collect()
}

fn to_num(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches('%').trim();
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

struct SeriesTable {
    labels: Vec<String>,
    names: Vec<String>,
    columns: Vec<Vec<f64>>,
}

/// 解析「标签, 系列1, 系列2…」表格（折线图 / 柱状图共用）。
fn parse_series_table(data: &str) -> Result<SeriesTable, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let header = if rows.len() >= 2
        && rows[0].len() >= 2
        && rows[0][1..].iter().any(|c| to_num(c).is_none())
    {
        Some(rows[0].clone())
    } else {
        None
    };
    let data_rows = if header.is_some() {
        &rows[1..]
    } else {
        &rows[..]
    };
    if data_rows.is_empty() {
        return Err("缺少数据行".to_string());
    }
    let single_numeric = data_rows
        .iter()
        .all(|r| r.len() == 1 && to_num(&r[0]).is_some());
    let mut labels = Vec::new();
    let mut raw: Vec<Vec<f64>> = Vec::new();
    if single_numeric {
        for (i, row) in data_rows.iter().enumerate() {
            labels.push((i + 1).to_string());
            raw.push(vec![to_num(&row[0]).unwrap_or(0.0)]);
        }
    } else {
        let ncols = data_rows
            .iter()
            .map(|r| r.len().saturating_sub(1))
            .max()
            .unwrap_or(0);
        if ncols == 0 {
            return Err("每行至少需要「标签, 数值」两列".to_string());
        }
        for (i, row) in data_rows.iter().enumerate() {
            let label = row.first().cloned().unwrap_or_default();
            labels.push(if label.is_empty() {
                (i + 1).to_string()
            } else {
                label
            });
            let mut vals = Vec::with_capacity(ncols);
            for c in 0..ncols {
                let cell = row.get(c + 1).map(String::as_str).unwrap_or("");
                vals.push(to_num(cell).unwrap_or(0.0));
            }
            raw.push(vals);
        }
    }
    let ncols = raw.first().map(|r| r.len()).unwrap_or(1);
    let mut columns = vec![Vec::with_capacity(raw.len()); ncols];
    for row in &raw {
        for c in 0..ncols {
            columns[c].push(row.get(c).copied().unwrap_or(0.0));
        }
    }
    let names: Vec<String> = (0..ncols)
        .map(|c| {
            header
                .as_ref()
                .and_then(|h| h.get(c + 1))
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| format!("系列{}", c + 1))
        })
        .collect();
    Ok(SeriesTable {
        labels,
        names,
        columns,
    })
}

/// 解析「名称, 数值」两列数据。
fn parse_label_values(data: &str) -> Result<Vec<(String, f64)>, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row.len() == 1 {
            if let Some(v) = to_num(&row[0]) {
                out.push(((i + 1).to_string(), v));
                continue;
            }
        }
        let label = row.first().cloned().unwrap_or_default();
        let value = row
            .get(1)
            .and_then(|s| to_num(s))
            .or_else(|| row.iter().skip(1).find_map(|s| to_num(s)))
            .ok_or_else(|| format!("第 {} 行缺少数值", i + 1))?;
        out.push((
            if label.is_empty() {
                (i + 1).to_string()
            } else {
                label
            },
            value,
        ));
    }
    Ok(out)
}

struct ScatterSeries {
    name: String,
    points: Vec<(f64, f64)>,
}

fn parse_scatter(data: &str) -> Result<Vec<ScatterSeries>, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut series: Vec<ScatterSeries> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let numeric: Vec<Option<f64>> = row.iter().map(|s| to_num(s)).collect();
        let (x, y, group) = if row.len() >= 3
            && numeric[0].is_some()
            && numeric[1].is_some()
            && numeric[2].is_none()
        {
            (numeric[0].unwrap(), numeric[1].unwrap(), row[2].clone())
        } else if row.len() >= 3
            && numeric[0].is_none()
            && numeric[1].is_some()
            && numeric[2].is_some()
        {
            (numeric[1].unwrap(), numeric[2].unwrap(), row[0].clone())
        } else if numeric.len() >= 2 && numeric[0].is_some() && numeric[1].is_some() {
            (
                numeric[0].unwrap(),
                numeric[1].unwrap(),
                "系列1".to_string(),
            )
        } else {
            return Err(format!("第 {} 行应为 x, y 两个数字", i + 1));
        };
        let name = if group.is_empty() {
            "系列1".to_string()
        } else {
            group
        };
        if let Some(s) = series.iter_mut().find(|s| s.name == name) {
            s.points.push((x, y));
        } else {
            series.push(ScatterSeries {
                name,
                points: vec![(x, y)],
            });
        }
    }
    Ok(series)
}

struct Candle {
    label: String,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
}

fn parse_candles(data: &str) -> Result<Vec<Candle>, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let nums: Vec<f64> = row.iter().filter_map(|s| to_num(s)).collect();
        if nums.len() < 4 {
            return Err(format!("第 {} 行需要 4 个价格数字", i + 1));
        }
        let label = row
            .first()
            .filter(|s| to_num(s).is_none())
            .cloned()
            .unwrap_or_else(|| (i + 1).to_string());
        out.push(Candle {
            label,
            open: nums[0],
            high: nums[1],
            low: nums[2],
            close: nums[3],
        });
    }
    Ok(out)
}

struct RadarData {
    axes: Vec<String>,
    series: Vec<(String, Vec<f64>)>,
}

fn parse_radar(data: &str) -> Result<RadarData, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let header = if rows.len() >= 2 && rows[0].iter().skip(1).any(|c| to_num(c).is_none()) {
        Some(rows[0].clone())
    } else {
        None
    };
    let data_rows = if header.is_some() {
        &rows[1..]
    } else {
        &rows[..]
    };
    if data_rows.is_empty() {
        return Err("缺少数据行".to_string());
    }
    let mut axes: Vec<String> = header
        .as_ref()
        .map(|h| {
            h.iter()
                .skip(1)
                .enumerate()
                .map(|(i, s)| {
                    if s.is_empty() {
                        format!("维度{}", i + 1)
                    } else {
                        s.clone()
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let mut series = Vec::new();
    for (i, row) in data_rows.iter().enumerate() {
        let (name, vals): (String, Vec<f64>) = if row.len() >= 2 && to_num(&row[0]).is_none() {
            (
                row[0].clone(),
                row.iter().skip(1).filter_map(|s| to_num(s)).collect(),
            )
        } else {
            (
                format!("系列{}", i + 1),
                row.iter().filter_map(|s| to_num(s)).collect(),
            )
        };
        if vals.is_empty() {
            return Err(format!("第 {} 行没有数值", i + 1));
        }
        series.push((name, vals));
    }
    if axes.is_empty() {
        let n = series.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
        axes = (1..=n).map(|i| format!("维度{i}")).collect();
    }
    let n = axes
        .len()
        .min(series.iter().map(|(_, v)| v.len()).min().unwrap_or(0));
    if n < 3 {
        return Err("雷达图至少需要 3 个维度".to_string());
    }
    axes.truncate(n);
    for (_, vals) in &mut series {
        vals.truncate(n);
    }
    Ok(RadarData { axes, series })
}

struct BoxStats {
    label: String,
    min: f64,
    q1: f64,
    median: f64,
    q3: f64,
    max: f64,
}

fn quantile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = (sorted.len() - 1) as f64 * p.clamp(0.0, 1.0);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let t = pos - lo as f64;
    sorted[lo] * (1.0 - t) + sorted[hi.min(sorted.len() - 1)] * t
}

fn parse_box_plot(data: &str) -> Result<Vec<BoxStats>, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let label = if row.len() >= 2 && to_num(&row[0]).is_none() {
            row[0].clone()
        } else {
            (i + 1).to_string()
        };
        let mut nums: Vec<f64> = if row.len() >= 2 && to_num(&row[0]).is_none() {
            row.iter().skip(1).filter_map(|s| to_num(s)).collect()
        } else {
            row.iter().filter_map(|s| to_num(s)).collect()
        };
        if nums.len() < 5 {
            return Err(format!("第 {} 行至少需要 5 个数字", i + 1));
        }
        if nums.len() == 5 {
            out.push(BoxStats {
                label,
                min: nums[0],
                q1: nums[1],
                median: nums[2],
                q3: nums[3],
                max: nums[4],
            });
        } else {
            nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            out.push(BoxStats {
                label,
                min: nums[0],
                q1: quantile(&nums, 0.25),
                median: quantile(&nums, 0.5),
                q3: quantile(&nums, 0.75),
                max: *nums.last().unwrap(),
            });
        }
    }
    Ok(out)
}

struct HeatmapData {
    cols: Vec<String>,
    rows: Vec<String>,
    values: Vec<Vec<f64>>,
}

fn parse_heatmap(data: &str) -> Result<HeatmapData, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let header = if rows.len() >= 2
        && (rows[0][0].is_empty() || rows[0].iter().skip(1).any(|c| to_num(c).is_none()))
    {
        Some(rows[0].clone())
    } else {
        None
    };
    let data_rows = if header.is_some() {
        &rows[1..]
    } else {
        &rows[..]
    };
    if data_rows.is_empty() {
        return Err("缺少数据行".to_string());
    }
    let mut col_labels: Vec<String> = header
        .as_ref()
        .map(|h| {
            h.iter()
                .skip(1)
                .enumerate()
                .map(|(i, s)| {
                    if s.is_empty() {
                        format!("列{}", i + 1)
                    } else {
                        s.clone()
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    // 无表头时列数取数据行里最多的数字列数。
    let mut row_labels = Vec::new();
    let mut values = Vec::new();
    for (i, row) in data_rows.iter().enumerate() {
        let (label, nums): (String, Vec<f64>) = if row.len() >= 2 && to_num(&row[0]).is_none() {
            (
                if row[0].is_empty() {
                    format!("行{}", i + 1)
                } else {
                    row[0].clone()
                },
                row.iter().skip(1).filter_map(|s| to_num(s)).collect(),
            )
        } else {
            (
                format!("行{}", i + 1),
                row.iter().filter_map(|s| to_num(s)).collect(),
            )
        };
        if nums.is_empty() {
            return Err(format!("第 {} 行没有数值", i + 1));
        }
        row_labels.push(label);
        values.push(nums);
    }
    let ncols = values.iter().map(|r| r.len()).max().unwrap_or(0);
    if col_labels.len() < ncols {
        for i in col_labels.len()..ncols {
            col_labels.push(format!("列{}", i + 1));
        }
    }
    col_labels.truncate(ncols);
    for row in &mut values {
        row.resize(ncols, 0.0);
    }
    Ok(HeatmapData {
        cols: col_labels,
        rows: row_labels,
        values,
    })
}

struct SunNode {
    name: String,
    value: f64,
    children: Vec<SunNode>,
}

impl SunNode {
    fn new(name: String) -> Self {
        Self {
            name,
            value: 0.0,
            children: Vec::new(),
        }
    }

    fn total(&self) -> f64 {
        if self.children.is_empty() {
            return self.value.max(0.0);
        }
        self.value.max(0.0) + self.children.iter().map(Self::total).sum::<f64>()
    }

    fn depth(&self) -> usize {
        if self.children.is_empty() {
            1
        } else {
            1 + self.children.iter().map(Self::depth).max().unwrap_or(0)
        }
    }
}

fn parse_sunburst(data: &str) -> Result<Vec<SunNode>, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut roots: Vec<SunNode> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row.len() < 2 {
            return Err(format!("第 {} 行应为「路径, 数值」", i + 1));
        }
        let path = row[0].trim();
        let value = row
            .iter()
            .skip(1)
            .rev()
            .find_map(|s| to_num(s))
            .ok_or_else(|| format!("第 {} 行缺少数值", i + 1))?;
        let parts: Vec<&str> = path
            .split(['/', '／', '>', '→'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            continue;
        }
        let mut level = &mut roots;
        for part in &parts {
            let idx = if let Some(pos) = level.iter().position(|n| n.name == *part) {
                pos
            } else {
                level.push(SunNode::new(part.to_string()));
                level.len() - 1
            };
            level = &mut level[idx].children;
        }
        // 上面循环把最后一段也建成了节点，这里把数值累加到该叶子节点上。
        if let Some(leaf) = find_child_mut(&mut roots, &parts) {
            leaf.value += value;
        }
    }
    if roots.is_empty() {
        return Err("暂无有效层级数据".to_string());
    }
    Ok(roots)
}

fn find_child_mut<'a>(roots: &'a mut [SunNode], parts: &[&str]) -> Option<&'a mut SunNode> {
    if parts.is_empty() {
        return None;
    }
    let first = roots.iter_mut().find(|n| n.name == parts[0])?;
    if parts.len() == 1 {
        return Some(first);
    }
    find_child_mut(&mut first.children, &parts[1..])
}

struct SankeyNode {
    name: String,
    layer: usize,
    value: f64,
    x: f32,
    y0: f32,
    y1: f32,
}

struct SankeyLink {
    from: usize,
    to: usize,
    value: f64,
}

struct SankeyData {
    nodes: Vec<SankeyNode>,
    links: Vec<SankeyLink>,
}

fn parse_sankey(data: &str) -> Result<SankeyData, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut nodes: Vec<SankeyNode> = Vec::new();
    let mut links: Vec<SankeyLink> = Vec::new();
    let index_of = |name: &str, nodes: &mut Vec<SankeyNode>| -> usize {
        if let Some(i) = nodes.iter().position(|n| n.name == name) {
            i
        } else {
            nodes.push(SankeyNode {
                name: name.to_string(),
                layer: 0,
                value: 0.0,
                x: 0.0,
                y0: 0.0,
                y1: 0.0,
            });
            nodes.len() - 1
        }
    };
    for (i, row) in rows.iter().enumerate() {
        if row.len() < 3 {
            return Err(format!("第 {} 行应为「来源, 目标, 数值」", i + 1));
        }
        let v = to_num(&row[2]).ok_or_else(|| format!("第 {} 行数值无效", i + 1))?;
        if v <= 0.0 {
            continue;
        }
        let from = index_of(row[0].trim(), &mut nodes);
        let to = index_of(row[1].trim(), &mut nodes);
        if from == to {
            continue;
        }
        links.push(SankeyLink { from, to, value: v });
    }
    if links.is_empty() {
        return Err("暂无有效流向数据".to_string());
    }
    let n = nodes.len();
    for link in &links {
        nodes[link.from].value += link.value;
        nodes[link.to].value += link.value;
    }
    // 最长路径分层（带环时做有限次松弛）。
    for _ in 0..n {
        let mut changed = false;
        for link in &links {
            let next = (nodes[link.from].layer + 1).min(n.saturating_sub(1));
            if nodes[link.to].layer < next {
                nodes[link.to].layer = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // 没有任何入边的源点统一归到第 0 层。
    let has_in = |idx: usize| links.iter().any(|l| l.to == idx);
    for (i, node) in nodes.iter_mut().enumerate() {
        if !has_in(i) {
            node.layer = 0;
        }
    }
    // 移除「所有边都指向它、但自身也连向更后面」造成的不连续空洞：按可达层重新标号。
    let mut used: Vec<usize> = nodes.iter().map(|n| n.layer).collect();
    used.sort_unstable();
    used.dedup();
    for node in &mut nodes {
        node.layer = used.iter().position(|&l| l == node.layer).unwrap_or(0);
    }
    Ok(SankeyData { nodes, links })
}

// ---------------------------------------------------------------------------
// 折线图 / 柱状图
// ---------------------------------------------------------------------------

fn draw_line(ctx: &mut DrawCtx, data: &str) {
    let table = match parse_series_table(data) {
        Ok(t) => t,
        Err(e) => return ctx.message(&e),
    };
    let mut top = ctx.content.top();
    if table.columns.len() > 1 {
        let h = draw_legend(ctx, &table.names, ctx.content.top() + 7.0 * ctx.z);
        top += h;
    }
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = top - ctx.content.top() + 4.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for col in &table.columns {
        for &v in col {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    let (lo, hi) = nice_range(min_v, max_v);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = table.labels.len();
    let x_of = |i: usize| -> f32 {
        if n <= 1 {
            plot.center().x
        } else {
            plot.left() + plot.width() * i as f32 / (n - 1) as f32
        }
    };
    // X 轴标签
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for (i, label) in table.labels.iter().enumerate() {
        if i % step != 0 {
            continue;
        }
        ctx.text(
            pos2(x_of(i), plot.bottom() + 10.0 * ctx.z),
            label.clone(),
            ctx.font_axis(),
            axis_color,
            Align2::CENTER_CENTER,
        );
    }
    // 折线与数据点
    for (s, col) in table.columns.iter().enumerate() {
        let color = palette_color(s);
        let points: Vec<Pos2> = col
            .iter()
            .enumerate()
            .map(|(i, &v)| pos2(x_of(i), y_of(plot, v, lo, hi)))
            .collect();
        ctx.line(points.clone(), 2.0 * ctx.z, color);
        for p in points {
            ctx.circle(
                p,
                2.8 * ctx.z,
                Some(color),
                Some((1.0 * ctx.z, Color32::WHITE)),
            );
        }
    }
}

fn draw_bar(ctx: &mut DrawCtx, data: &str) {
    let table = match parse_series_table(data) {
        Ok(t) => t,
        Err(e) => return ctx.message(&e),
    };
    let mut top = ctx.content.top();
    if table.columns.len() > 1 {
        let h = draw_legend(ctx, &table.names, ctx.content.top() + 7.0 * ctx.z);
        top += h;
    }
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = top - ctx.content.top() + 4.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let mut min_v = 0.0_f64;
    let mut max_v = 0.0_f64;
    for col in &table.columns {
        for &v in col {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    let (lo, hi) = nice_range(min_v, max_v);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = table.labels.len().max(1);
    let series = table.columns.len().max(1);
    let group_w = plot.width() / n as f32;
    let inner_w = group_w * 0.72;
    let bar_w = (inner_w / series as f32).max(1.0);
    let zero_y = y_of(plot, 0.0, lo, hi);
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for i in 0..n {
        let group_x = plot.left() + i as f32 * group_w + (group_w - inner_w) * 0.5;
        for (s, col) in table.columns.iter().enumerate() {
            let Some(&v) = col.get(i) else { continue };
            let x = group_x + s as f32 * bar_w;
            let y = y_of(plot, v, lo, hi);
            let rect = Rect::from_min_max(
                pos2(x + bar_w * 0.06, y.min(zero_y)),
                pos2(x + bar_w * 0.94, y.max(zero_y)),
            );
            let rect = if rect.height() < 1.0 {
                Rect::from_min_max(rect.min, pos2(rect.max.x, rect.min.y + 1.0))
            } else {
                rect
            };
            ctx.rect(rect, 1.5 * ctx.z, Some(palette_color(s)), None);
        }
        if i % step == 0 {
            ctx.text(
                pos2(
                    plot.left() + (i as f32 + 0.5) * group_w,
                    plot.bottom() + 10.0 * ctx.z,
                ),
                table.labels[i].clone(),
                ctx.font_axis(),
                axis_color,
                Align2::CENTER_CENTER,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 饼状图
// ---------------------------------------------------------------------------

fn draw_pie(ctx: &mut DrawCtx, data: &str) {
    let items = match parse_label_values(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let items: Vec<(String, f64)> = items.into_iter().filter(|(_, v)| *v > 0.0).collect();
    let total: f64 = items.iter().map(|(_, v)| *v).sum();
    if items.is_empty() || total <= 0.0 {
        return ctx.message("饼图需要大于 0 的数值");
    }
    let area = ctx.content;
    let legend_w = if area.width() > area.height() * 1.25 {
        (area.width() * 0.34).max(70.0 * ctx.z)
    } else {
        0.0
    };
    let pie_area = Rect::from_min_max(area.min, pos2(area.right() - legend_w, area.bottom()));
    let radius = (pie_area.width().min(pie_area.height()) * 0.44).max(4.0);
    let center = pie_area.center();
    let mut angle = -std::f32::consts::FRAC_PI_2;
    for (i, (name, value)) in items.iter().enumerate() {
        let sweep = (*value / total * TAU) as f32;
        let color = palette_color(i);
        // 超过 180° 的扇区切成两段，保证每个多边形是凸的。
        let chunks = (sweep / (std::f32::consts::PI * 0.9)).ceil().max(1.0) as usize;
        let chunk_sweep = sweep / chunks as f32;
        for c in 0..chunks {
            let a0 = angle + chunk_sweep * c as f32;
            let a1 = a0 + chunk_sweep;
            let segs = ((a1 - a0) / 0.12).ceil().max(2.0) as usize;
            let mut pts = Vec::with_capacity(segs + 2);
            pts.push(center);
            for s in 0..=segs {
                let a = a0 + (a1 - a0) * s as f32 / segs as f32;
                pts.push(pos2(
                    center.x + radius * a.cos(),
                    center.y + radius * a.sin(),
                ));
            }
            ctx.polygon(pts, color, None);
        }
        let frac = *value / total;
        if frac >= 0.07 {
            let mid = angle + sweep * 0.5;
            let p = pos2(
                center.x + radius * 0.62 * mid.cos(),
                center.y + radius * 0.62 * mid.sin(),
            );
            ctx.text(
                p,
                format!("{:.0}%", frac * 100.0),
                ctx.font_small(),
                Color32::WHITE,
                Align2::CENTER_CENTER,
            );
        }
        angle += sweep;
        let _ = name;
    }
    if legend_w > 0.0 {
        let lx = pie_area.right() + 8.0 * ctx.z;
        let row_h = (14.0 * ctx.z).max(9.0);
        let max_rows = ((area.height() / row_h).floor() as usize).max(1);
        let rows = items.len().min(max_rows);
        let start_y = center.y - (rows as f32 - 1.0) * row_h * 0.5;
        for i in 0..rows {
            let (name, value) = &items[i];
            let y = start_y + i as f32 * row_h;
            let sw = 8.0 * ctx.z;
            ctx.rect(
                Rect::from_min_size(pos2(lx, y - sw * 0.5), vec2(sw, sw)),
                1.5,
                Some(palette_color(i)),
                None,
            );
            let text = format!("{}  {:.0}%", name, value / total * 100.0);
            ctx.text(
                pos2(lx + sw + 4.0 * ctx.z, y),
                text,
                ctx.font_small(),
                ctx.style.text,
                Align2::LEFT_CENTER,
            );
        }
        if items.len() > rows {
            ctx.text(
                pos2(lx, start_y + rows as f32 * row_h),
                format!("+{} 项", items.len() - rows),
                ctx.font_axis(),
                ctx.style.text.gamma_multiply(0.6),
                Align2::LEFT_CENTER,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 散点图
// ---------------------------------------------------------------------------

fn draw_scatter(ctx: &mut DrawCtx, data: &str) {
    let series = match parse_scatter(data) {
        Ok(s) => s,
        Err(e) => return ctx.message(&e),
    };
    let mut top = ctx.content.top();
    if series.len() > 1 {
        let names: Vec<String> = series.iter().map(|s| s.name.clone()).collect();
        let h = draw_legend(ctx, &names, ctx.content.top() + 7.0 * ctx.z);
        top += h;
    }
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = top - ctx.content.top() + 4.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
    for s in &series {
        for &(x, y) in &s.points {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    let (x_lo, x_hi) = nice_range(min_x, max_x);
    let (y_lo, y_hi) = nice_range(min_y, max_y);
    let plot = draw_axes(ctx, y_lo, y_hi, (left, right, top_margin, bottom));
    let grid = ctx.style.text.gamma_multiply(0.16);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for i in 0..=4 {
        let t = i as f64 / 4.0;
        let xv = x_lo + (x_hi - x_lo) * t;
        let x = plot.left() + plot.width() * t as f32;
        ctx.line(vec![pos2(x, plot.top()), pos2(x, plot.bottom())], 1.0, grid);
        ctx.text(
            pos2(x, plot.bottom() + 10.0 * ctx.z),
            fmt_num(xv),
            ctx.font_axis(),
            axis_color,
            Align2::CENTER_CENTER,
        );
    }
    for (s, sr) in series.iter().enumerate() {
        let color = palette_color(s);
        for &(x, y) in &sr.points {
            let px = plot.left() + ((x - x_lo) / (x_hi - x_lo).max(1e-9)) as f32 * plot.width();
            let py = y_of(plot, y, y_lo, y_hi);
            ctx.circle(
                pos2(px, py),
                3.5 * ctx.z,
                Some(with_alpha(color, 220)),
                Some((0.8 * ctx.z, Color32::WHITE)),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// K 线图
// ---------------------------------------------------------------------------

fn draw_candlestick(ctx: &mut DrawCtx, data: &str) {
    let candles = match parse_candles(data) {
        Ok(c) => c,
        Err(e) => return ctx.message(&e),
    };
    draw_candle_series(ctx, &candles);
}

fn draw_candle_series(ctx: &mut DrawCtx, candles: &[Candle]) {
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = 6.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in candles {
        lo = lo.min(c.low.min(c.open).min(c.close));
        hi = hi.max(c.high.max(c.open).max(c.close));
    }
    let (lo, hi) = nice_range(lo, hi);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = candles.len().max(1);
    let slot = plot.width() / n as f32;
    let body_w = (slot * 0.58).clamp(1.5 * ctx.z, 14.0 * ctx.z);
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for (i, c) in candles.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let color = if c.close >= c.open {
            UP_COLOR
        } else {
            DOWN_COLOR
        };
        let y_high = y_of(plot, c.high, lo, hi);
        let y_low = y_of(plot, c.low, lo, hi);
        ctx.line(vec![pos2(cx, y_high), pos2(cx, y_low)], 1.2 * ctx.z, color);
        let y_open = y_of(plot, c.open, lo, hi);
        let y_close = y_of(plot, c.close, lo, hi);
        let rect = Rect::from_min_max(
            pos2(cx - body_w * 0.5, y_open.min(y_close)),
            pos2(
                cx + body_w * 0.5,
                y_open.max(y_close).max(y_open.min(y_close) + 1.0),
            ),
        );
        ctx.rect(rect, 0.5, Some(color), None);
        if i % step == 0 {
            ctx.text(
                pos2(cx, plot.bottom() + 10.0 * ctx.z),
                c.label.clone(),
                ctx.font_axis(),
                axis_color,
                Align2::CENTER_CENTER,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 雷达图
// ---------------------------------------------------------------------------

fn draw_radar(ctx: &mut DrawCtx, data: &str) {
    let radar = match parse_radar(data) {
        Ok(r) => r,
        Err(e) => return ctx.message(&e),
    };
    let mut top = ctx.content.top();
    if radar.series.len() > 1 {
        let names: Vec<String> = radar.series.iter().map(|(n, _)| n.clone()).collect();
        let h = draw_legend(ctx, &names, ctx.content.top() + 7.0 * ctx.z);
        top += h;
    }
    let area = Rect::from_min_max(pos2(ctx.content.left(), top), ctx.content.max);
    let center = area.center();
    let radius = (area.width().min(area.height()) * 0.33).max(6.0);
    let n = radar.axes.len();
    let max_val = radar
        .series
        .iter()
        .flat_map(|(_, v)| v.iter())
        .cloned()
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let max_val = max_val * 1.12;
    let grid = ctx.style.text.gamma_multiply(0.22);
    let axis_color = ctx.style.text.gamma_multiply(0.65);
    let angle_of =
        |i: usize| -> f32 { -std::f32::consts::FRAC_PI_2 + TAU as f32 * i as f32 / n as f32 };
    for ring in 1..=4 {
        let r = radius * ring as f32 / 4.0;
        let pts: Vec<Pos2> = (0..n)
            .map(|i| {
                let a = angle_of(i);
                pos2(center.x + r * a.cos(), center.y + r * a.sin())
            })
            .collect();
        let mut closed = pts.clone();
        closed.push(pts[0]);
        ctx.line(closed, 1.0, grid);
    }
    for i in 0..n {
        let a = angle_of(i);
        let dir = vec2(a.cos(), a.sin());
        ctx.line(vec![center, center + dir * radius], 1.0, grid);
        let p = center + dir * (radius + 10.0 * ctx.z);
        let align = if a.cos() > 0.35 {
            Align2::LEFT_CENTER
        } else if a.cos() < -0.35 {
            Align2::RIGHT_CENTER
        } else if a.sin() > 0.0 {
            Align2::CENTER_TOP
        } else {
            Align2::CENTER_BOTTOM
        };
        ctx.text(p, radar.axes[i].clone(), ctx.font_axis(), axis_color, align);
    }
    for (s, (_, values)) in radar.series.iter().enumerate() {
        let color = palette_color(s);
        let pts: Vec<Pos2> = values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let a = angle_of(i);
                let r = (v / max_val).clamp(0.0, 1.0) as f32 * radius;
                pos2(center.x + r * a.cos(), center.y + r * a.sin())
            })
            .collect();
        ctx.polygon(
            pts.clone(),
            with_alpha(color, 70),
            Some((1.8 * ctx.z, color)),
        );
        for p in pts {
            ctx.circle(
                p,
                2.6 * ctx.z,
                Some(color),
                Some((0.8 * ctx.z, Color32::WHITE)),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 盒须图
// ---------------------------------------------------------------------------

fn draw_box_plot(ctx: &mut DrawCtx, data: &str) {
    let boxes = match parse_box_plot(data) {
        Ok(b) => b,
        Err(e) => return ctx.message(&e),
    };
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = 8.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for b in &boxes {
        lo = lo.min(b.min);
        hi = hi.max(b.max);
    }
    let (lo, hi) = nice_range(lo, hi);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = boxes.len().max(1);
    let slot = plot.width() / n as f32;
    let box_w = (slot * 0.5).clamp(4.0 * ctx.z, 42.0 * ctx.z);
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for (i, b) in boxes.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let color = palette_color(i);
        let y_min = y_of(plot, b.min, lo, hi);
        let y_q1 = y_of(plot, b.q1, lo, hi);
        let y_med = y_of(plot, b.median, lo, hi);
        let y_q3 = y_of(plot, b.q3, lo, hi);
        let y_max = y_of(plot, b.max, lo, hi);
        // 须
        ctx.line(vec![pos2(cx, y_min), pos2(cx, y_q1)], 1.2 * ctx.z, color);
        ctx.line(vec![pos2(cx, y_q3), pos2(cx, y_max)], 1.2 * ctx.z, color);
        ctx.line(
            vec![
                pos2(cx - box_w * 0.28, y_min),
                pos2(cx + box_w * 0.28, y_min),
            ],
            1.2 * ctx.z,
            color,
        );
        ctx.line(
            vec![
                pos2(cx - box_w * 0.28, y_max),
                pos2(cx + box_w * 0.28, y_max),
            ],
            1.2 * ctx.z,
            color,
        );
        // 箱体
        ctx.rect(
            Rect::from_min_max(
                pos2(cx - box_w * 0.5, y_q3.min(y_q1)),
                pos2(cx + box_w * 0.5, y_q3.max(y_q1)),
            ),
            2.0,
            Some(with_alpha(color, 90)),
            Some((1.4 * ctx.z, color)),
        );
        ctx.line(
            vec![pos2(cx - box_w * 0.5, y_med), pos2(cx + box_w * 0.5, y_med)],
            2.2 * ctx.z,
            color,
        );
        if i % step == 0 {
            ctx.text(
                pos2(cx, plot.bottom() + 10.0 * ctx.z),
                b.label.clone(),
                ctx.font_axis(),
                axis_color,
                Align2::CENTER_CENTER,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 热力图
// ---------------------------------------------------------------------------

fn draw_heatmap(ctx: &mut DrawCtx, data: &str) {
    let hm = match parse_heatmap(data) {
        Ok(h) => h,
        Err(e) => return ctx.message(&e),
    };
    let nrows = hm.rows.len().max(1);
    let ncols = hm.values.first().map(|r| r.len()).unwrap_or(1).max(1);
    let label_size = ctx.font_axis();
    let max_row_chars = hm.rows.iter().map(|s| s.chars().count()).max().unwrap_or(0);
    let left =
        (max_row_chars as f32 * label_size * 0.95 + 8.0 * ctx.z).clamp(20.0 * ctx.z, 90.0 * ctx.z);
    let top = if hm.cols.iter().any(|c| !c.starts_with("列")) {
        18.0 * ctx.z
    } else {
        4.0 * ctx.z
    };
    let area = Rect::from_min_max(
        pos2(ctx.content.left() + left, ctx.content.top() + top),
        pos2(
            ctx.content.right() - 2.0 * ctx.z,
            ctx.content.bottom() - 2.0 * ctx.z,
        ),
    );
    if area.width() < 12.0 || area.height() < 12.0 {
        return ctx.message("节点太小，无法绘制热力图");
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for row in &hm.values {
        for &v in row {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let span = if (hi - lo).abs() < 1e-9 { 1.0 } else { hi - lo };
    let low_color = Color32::from_rgb(0xDB, 0xEA, 0xFE);
    let high_color = Color32::from_rgb(0x1D, 0x4E, 0xD8);
    let cw = area.width() / ncols as f32;
    let ch = area.height() / nrows as f32;
    let axis_color = ctx.style.text.gamma_multiply(0.65);
    for c in 0..ncols {
        if top > 8.0 * ctx.z {
            ctx.text(
                pos2(
                    area.left() + (c as f32 + 0.5) * cw,
                    area.top() - 8.0 * ctx.z,
                ),
                hm.cols.get(c).cloned().unwrap_or_default(),
                label_size,
                axis_color,
                Align2::CENTER_CENTER,
            );
        }
    }
    for r in 0..nrows {
        let y = area.top() + r as f32 * ch;
        ctx.text(
            pos2(area.left() - 5.0 * ctx.z, y + ch * 0.5),
            hm.rows.get(r).cloned().unwrap_or_default(),
            label_size,
            axis_color,
            Align2::RIGHT_CENTER,
        );
        for c in 0..ncols {
            let v = hm
                .values
                .get(r)
                .and_then(|row| row.get(c))
                .copied()
                .unwrap_or(0.0);
            let t = ((v - lo) / span).clamp(0.0, 1.0) as f32;
            let fill = mix(low_color, high_color, t);
            let cell = Rect::from_min_size(pos2(area.left() + c as f32 * cw, y), vec2(cw, ch));
            ctx.rect(cell.shrink(0.6), 1.0, Some(fill), None);
            if cw > 20.0 * ctx.z && ch > 13.0 * ctx.z {
                ctx.text(
                    cell.center(),
                    fmt_num(v),
                    (8.0 * ctx.z).max(5.0),
                    if t > 0.55 {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(30, 41, 59)
                    },
                    Align2::CENTER_CENTER,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 旭日图
// ---------------------------------------------------------------------------

fn annular_sector(
    center: Pos2,
    inner: f32,
    outer: f32,
    a0: f32,
    a1: f32,
    color: Color32,
    shapes: &mut Vec<ChartShape>,
) {
    let sweep = a1 - a0;
    if sweep <= 1e-4 {
        return;
    }
    let chunks = (sweep / 0.22).ceil().max(1.0) as usize;
    let step = sweep / chunks as f32;
    for c in 0..chunks {
        let s0 = a0 + step * c as f32;
        let s1 = s0 + step;
        let p = |r: f32, a: f32| pos2(center.x + r * a.cos(), center.y + r * a.sin());
        shapes.push(ChartShape::Polygon {
            points: vec![p(outer, s0), p(outer, s1), p(inner, s1), p(inner, s0)],
            fill: color,
            stroke: None,
        });
    }
}

fn draw_sunburst_node(
    node: &SunNode,
    depth: usize,
    a0: f32,
    a1: f32,
    center: Pos2,
    hole: f32,
    band: f32,
    color: Color32,
    base_total: f64,
    max_depth: usize,
    z: f32,
    style: &ArchitectureStyle,
    shapes: &mut Vec<ChartShape>,
) {
    let total = node.total();
    if total <= 0.0 || a1 - a0 <= 1e-4 {
        return;
    }
    let inner = hole + band * depth as f32;
    let outer = inner + band - 1.2 * z;
    let fill = if depth == 0 {
        color
    } else {
        shade(color, 0.14 * depth as f32)
    };
    annular_sector(center, inner, outer, a0, a1, fill, shapes);
    // 只在扇区足够宽时写字
    let mid = (a0 + a1) * 0.5;
    let mid_r = (inner + outer) * 0.5;
    let arc = (a1 - a0) * mid_r;
    let size = (9.0 * z).max(5.0);
    let label = node.name.chars().take(6).collect::<String>();
    let need = label.chars().count() as f32 * size * 0.95 + 4.0;
    if arc > need && band > 10.0 * z {
        shapes.push(ChartShape::Text {
            pos: pos2(center.x + mid_r * mid.cos(), center.y + mid_r * mid.sin()),
            text: label,
            size,
            color: text_on(fill),
            align: Align2::CENTER_CENTER,
        });
    }
    let child_total = node.total();
    let mut cursor = a0;
    for (i, child) in node.children.iter().enumerate() {
        let ct = child.total();
        if ct <= 0.0 || child_total <= 0.0 {
            continue;
        }
        let span = (a1 - a0) * (ct / child_total) as f32;
        let child_color = if depth == 0 { palette_color(i) } else { color };
        draw_sunburst_node(
            child,
            depth + 1,
            cursor,
            cursor + span,
            center,
            hole,
            band,
            child_color,
            base_total,
            max_depth,
            z,
            style,
            shapes,
        );
        cursor += span;
    }
}

fn draw_sunburst(ctx: &mut DrawCtx, data: &str) {
    let roots = match parse_sunburst(data) {
        Ok(r) => r,
        Err(e) => return ctx.message(&e),
    };
    let total: f64 = roots.iter().map(SunNode::total).sum();
    if total <= 0.0 {
        return ctx.message("旭日图需要大于 0 的数值");
    }
    let max_depth = roots.iter().map(SunNode::depth).max().unwrap_or(1);
    let area = ctx.content;
    let radius = (area.width().min(area.height()) * 0.46).max(6.0);
    let center = area.center();
    let hole = radius * 0.18;
    let band = (radius - hole) / max_depth as f32;
    let mut angle = -std::f32::consts::FRAC_PI_2;
    for (i, root) in roots.iter().enumerate() {
        let rt = root.total();
        if rt <= 0.0 {
            continue;
        }
        let span = ((rt / total) as f32) * TAU as f32;
        draw_sunburst_node(
            root,
            0,
            angle,
            angle + span,
            center,
            hole,
            band,
            palette_color(i),
            total,
            max_depth,
            ctx.z,
            ctx.style,
            ctx.shapes,
        );
        angle += span;
    }
}

// ---------------------------------------------------------------------------
// 桑基图
// ---------------------------------------------------------------------------

fn draw_sankey(ctx: &mut DrawCtx, data: &str) {
    let mut sk = match parse_sankey(data) {
        Ok(s) => s,
        Err(e) => return ctx.message(&e),
    };
    let area = ctx.content;
    if area.width() < 40.0 || area.height() < 30.0 {
        return ctx.message("节点太小，无法绘制桑基图");
    }
    let max_layer = sk.nodes.iter().map(|n| n.layer).max().unwrap_or(0);
    let layers = max_layer + 1;
    let node_w = (10.0 * ctx.z).max(4.0);
    let left = 4.0 * ctx.z;
    let right = 4.0 * ctx.z;
    let gap = 6.0 * ctx.z;
    let usable_w = (area.width() - left - right - node_w).max(1.0);
    for node in &mut sk.nodes {
        node.x = if layers <= 1 {
            area.center().x - node_w * 0.5
        } else {
            area.left() + left + usable_w * node.layer as f32 / (layers - 1) as f32
        };
    }
    // 计算每层总权重与最大层总权重，决定纵向比例。
    let mut layer_totals = vec![0.0_f64; layers];
    for node in &sk.nodes {
        layer_totals[node.layer] += node.value;
    }
    let max_layer_total = layer_totals
        .iter()
        .cloned()
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let avail_h = (area.height() - 4.0 * ctx.z).max(10.0);
    let scale = avail_h as f64 / max_layer_total;
    // 给每层节点分配 y 区间：先按 value 高度，再整体垂直居中。
    for layer in 0..layers {
        let indices: Vec<usize> = sk
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.layer == layer)
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            continue;
        }
        let heights: Vec<f32> = indices
            .iter()
            .map(|&i| (sk.nodes[i].value * scale) as f32)
            .collect();
        let gaps = gap * (indices.len().saturating_sub(1)) as f32;
        let total_h: f32 = heights.iter().sum::<f32>() + gaps;
        let start_y = area.center().y - total_h * 0.5;
        let mut y = start_y;
        for (k, &i) in indices.iter().enumerate() {
            let h = heights[k].max(2.0 * ctx.z);
            sk.nodes[i].y0 = y;
            sk.nodes[i].y1 = y + h;
            y += h + gap;
        }
    }
    // 每条边在源节点右侧 / 目标节点左侧的纵向偏移：先按另一端的 y 排序减少交叉。
    let mut out_order: Vec<Vec<usize>> = vec![Vec::new(); sk.nodes.len()];
    let mut in_order: Vec<Vec<usize>> = vec![Vec::new(); sk.nodes.len()];
    for (i, link) in sk.links.iter().enumerate() {
        out_order[link.from].push(i);
        in_order[link.to].push(i);
    }
    for list in &mut out_order {
        list.sort_by(|&a, &b| {
            let ta = sk.nodes[sk.links[a].to].y0;
            let tb = sk.nodes[sk.links[b].to].y0;
            ta.partial_cmp(&tb).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    for list in &mut in_order {
        list.sort_by(|&a, &b| {
            let sa = sk.nodes[sk.links[a].from].y0;
            let sb = sk.nodes[sk.links[b].from].y0;
            sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let mut out_band_of: Vec<(f32, f32)> = vec![(0.0, 0.0); sk.links.len()];
    for (node_idx, list) in out_order.iter().enumerate() {
        let total_out: f64 = list
            .iter()
            .map(|&i| sk.links[i].value)
            .sum::<f64>()
            .max(1e-9);
        let h_full = sk.nodes[node_idx].y1 - sk.nodes[node_idx].y0;
        let mut cursor = sk.nodes[node_idx].y0;
        for &li in list {
            let h = (sk.links[li].value / total_out) as f32 * h_full;
            out_band_of[li] = (cursor, cursor + h);
            cursor += h;
        }
    }
    let mut in_band_of: Vec<(f32, f32)> = vec![(0.0, 0.0); sk.links.len()];
    for (node_idx, list) in in_order.iter().enumerate() {
        let total_in: f64 = list
            .iter()
            .map(|&i| sk.links[i].value)
            .sum::<f64>()
            .max(1e-9);
        let h_full = sk.nodes[node_idx].y1 - sk.nodes[node_idx].y0;
        let mut cursor = sk.nodes[node_idx].y0;
        for &li in list {
            let h = (sk.links[li].value / total_in) as f32 * h_full;
            in_band_of[li] = (cursor, cursor + h);
            cursor += h;
        }
    }
    // 先画带子：沿三次贝塞尔采样成一段段凸四边形。
    let steps = 18usize;
    for (li, link) in sk.links.iter().enumerate() {
        let src = &sk.nodes[link.from];
        let dst = &sk.nodes[link.to];
        let x0 = src.x + node_w;
        let x1 = dst.x;
        let c = ((x1 - x0) * 0.45).max(6.0 * ctx.z);
        let (st0, st1) = out_band_of[li];
        let (dt0, dt1) = in_band_of[li];
        let curve = |t: f32, a: f32, b: f32| -> Pos2 {
            let mt = 1.0 - t;
            let x = mt * mt * mt * x0
                + 3.0 * mt * mt * t * (x0 + c)
                + 3.0 * mt * t * t * (x1 - c)
                + t * t * t * x1;
            let s = t * t * (3.0 - 2.0 * t);
            pos2(x, a + (b - a) * s)
        };
        let color = with_alpha(palette_color(link.from), 95);
        for s in 0..steps {
            let t0 = s as f32 / steps as f32;
            let t1 = (s + 1) as f32 / steps as f32;
            let top0 = curve(t0, st0, dt0);
            let top1 = curve(t1, st0, dt0);
            let bot0 = curve(t0, st1, dt1);
            let bot1 = curve(t1, st1, dt1);
            ctx.polygon(vec![top0, top1, bot1, bot0], color, None);
        }
    }
    // 再画节点条与名称
    for (i, node) in sk.nodes.iter().enumerate() {
        let color = palette_color(i);
        ctx.rect(
            Rect::from_min_max(pos2(node.x, node.y0), pos2(node.x + node_w, node.y1)),
            1.5,
            Some(color),
            None,
        );
        let mid_y = (node.y0 + node.y1) * 0.5;
        if node.layer == max_layer && layers > 1 {
            ctx.text(
                pos2(node.x - 4.0 * ctx.z, mid_y),
                node.name.clone(),
                ctx.font_small(),
                ctx.style.text,
                Align2::RIGHT_CENTER,
            );
        } else {
            ctx.text(
                pos2(node.x + node_w + 4.0 * ctx.z, mid_y),
                node.name.clone(),
                ctx.font_small(),
                ctx.style.text,
                Align2::LEFT_CENTER,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 漏斗图
// ---------------------------------------------------------------------------

fn draw_funnel(ctx: &mut DrawCtx, data: &str) {
    let mut items = match parse_label_values(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let items: Vec<(String, f64)> = items.drain(..).filter(|(_, v)| *v >= 0.0).collect();
    if items.is_empty() {
        return ctx.message("暂无数据");
    }
    let mut sorted = items;
    sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let max_v = sorted.iter().map(|(_, v)| *v).fold(0.0_f64, f64::max);
    if max_v <= 0.0 {
        return ctx.message("漏斗图需要大于 0 的数值");
    }
    let area = ctx.content;
    let n = sorted.len();
    let stage_h = area.height() / n as f32;
    let max_w = area.width() * 0.78;
    let cx = area.center().x;
    let total: f64 = sorted.iter().map(|(_, v)| *v).sum();
    for i in 0..n {
        let (label, value) = &sorted[i];
        let w_top = (value / max_v) as f32 * max_w;
        let w_bot = if i + 1 < n {
            (sorted[i + 1].1 / max_v) as f32 * max_w
        } else {
            w_top * 0.72
        };
        let y0 = area.top() + i as f32 * stage_h;
        let y1 = y0 + stage_h - 1.5 * ctx.z;
        let color = palette_color(i);
        ctx.polygon(
            vec![
                pos2(cx - w_top * 0.5, y0),
                pos2(cx + w_top * 0.5, y0),
                pos2(cx + w_bot * 0.5, y1),
                pos2(cx - w_bot * 0.5, y1),
            ],
            color,
            Some((0.8 * ctx.z, Color32::WHITE)),
        );
        if stage_h > 15.0 * ctx.z {
            let text = format!(
                "{}  {:.0}%",
                label,
                if total > 0.0 {
                    value / total * 100.0
                } else {
                    0.0
                }
            );
            let min_w = w_top.min(w_bot);
            let max_chars = (min_w / (9.0 * ctx.z * 0.95)).floor() as usize;
            if max_chars >= 2 {
                let shown: String = text.chars().take(max_chars).collect();
                ctx.text(
                    pos2(cx, (y0 + y1) * 0.5),
                    shown,
                    ctx.font_small(),
                    text_on(color),
                    Align2::CENTER_CENTER,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 瀑布图
// ---------------------------------------------------------------------------

fn draw_waterfall(ctx: &mut DrawCtx, data: &str) {
    let rows = match parse_label_values(data) {
        Ok(r) => r,
        Err(e) => return ctx.message(&e),
    };
    if rows.is_empty() {
        return ctx.message("暂无数据");
    }
    struct Bar {
        label: String,
        start: f64,
        end: f64,
        delta: f64,
        total: bool,
    }
    let mut bars = Vec::new();
    let mut running = 0.0_f64;
    for (label, value) in rows {
        let lower = label.to_ascii_lowercase();
        let is_total = label.contains("合计")
            || label.contains("总计")
            || label.contains("小计")
            || lower.starts_with("total");
        if is_total {
            bars.push(Bar {
                label,
                start: 0.0,
                end: running,
                delta: running,
                total: true,
            });
        } else {
            let start = running;
            let end = running + value;
            bars.push(Bar {
                label,
                start,
                end,
                delta: value,
                total: false,
            });
            running = end;
        }
    }
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = 10.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
    for b in &bars {
        lo = lo.min(b.start).min(b.end);
        hi = hi.max(b.start).max(b.end);
    }
    let (lo, hi) = nice_range(lo, hi);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let zero_y = y_of(plot, 0.0, lo, hi);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    let n = bars.len().max(1);
    let slot = plot.width() / n as f32;
    let bar_w = (slot * 0.58).clamp(4.0 * ctx.z, 42.0 * ctx.z);
    let step = x_label_step(n, plot.width(), ctx.z);
    let mut prev_end: Option<f32> = None;
    for (i, b) in bars.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let y_start = y_of(plot, b.start, lo, hi);
        let y_end = y_of(plot, b.end, lo, hi);
        if let Some(pe) = prev_end {
            // 连接线（虚线感用细线代替）
            ctx.line(
                vec![pos2(cx - slot * 0.5, pe), pos2(cx - bar_w * 0.5, pe)],
                1.0,
                ctx.style.text.gamma_multiply(0.35),
            );
        }
        let y_top = y_start.min(y_end);
        let y_bot = y_start.max(y_end);
        let rect = Rect::from_min_max(
            pos2(cx - bar_w * 0.5, y_top),
            pos2(cx + bar_w * 0.5, y_bot.max(y_top + 1.0)),
        );
        let color = if b.total {
            TOTAL_COLOR
        } else if b.delta >= 0.0 {
            DOWN_COLOR
        } else {
            UP_COLOR
        };
        ctx.rect(rect, 1.5, Some(color), None);
        // 数值标签
        let sign = if b.total {
            String::new()
        } else if b.delta >= 0.0 {
            "+".to_string()
        } else {
            String::new()
        };
        let label = format!("{sign}{}", fmt_num(b.delta));
        if slot > 24.0 * ctx.z {
            ctx.text(
                pos2(cx, y_top - 5.0 * ctx.z),
                label,
                ctx.font_axis(),
                ctx.style.text.gamma_multiply(0.7),
                Align2::CENTER_BOTTOM,
            );
        }
        if i % step == 0 {
            ctx.text(
                pos2(cx, plot.bottom() + 10.0 * ctx.z),
                b.label.clone(),
                ctx.font_axis(),
                axis_color,
                Align2::CENTER_CENTER,
            );
        }
        prev_end = Some(y_end);
    }
    // 零基线强调
    ctx.line(
        vec![pos2(plot.left(), zero_y), pos2(plot.right(), zero_y)],
        1.2 * ctx.z,
        ctx.style.text.gamma_multiply(0.55),
    );
}

// ---------------------------------------------------------------------------
// 金融级图表：OHLC / Heikin-Ashi / Renko / 分时面积 / 成交量 / 指标
// ---------------------------------------------------------------------------

fn parse_close_series(data: &str) -> Result<(Vec<String>, Vec<f64>), String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut labels = Vec::with_capacity(rows.len());
    let mut values = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let nums: Vec<f64> = row.iter().filter_map(|s| to_num(s)).collect();
        let Some(&v) = nums.last() else {
            return Err(format!("第 {} 行缺少数值", i + 1));
        };
        let label = row
            .first()
            .filter(|s| to_num(s).is_none())
            .cloned()
            .unwrap_or_else(|| (i + 1).to_string());
        labels.push(label);
        values.push(v);
    }
    Ok((labels, values))
}

struct VolumeBar {
    label: String,
    close: f64,
    volume: f64,
}

fn parse_volume(data: &str) -> Result<Vec<VolumeBar>, String> {
    let rows = parse_rows(data);
    if rows.is_empty() {
        return Err("暂无数据".to_string());
    }
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let nums: Vec<f64> = row.iter().filter_map(|s| to_num(s)).collect();
        if nums.len() < 2 {
            return Err(format!("第 {} 行需要 收盘, 成交量 两个数字", i + 1));
        }
        let label = row
            .first()
            .filter(|s| to_num(s).is_none())
            .cloned()
            .unwrap_or_else(|| (i + 1).to_string());
        out.push(VolumeBar {
            label,
            close: nums[0],
            volume: nums[1].max(0.0),
        });
    }
    Ok(out)
}

fn sma_values(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; values.len()];
    if period == 0 {
        return out;
    }
    let mut sum = 0.0;
    for (i, &v) in values.iter().enumerate() {
        sum += v;
        if i >= period {
            sum -= values[i - period];
        }
        if i + 1 >= period {
            out[i] = Some(sum / period as f64);
        }
    }
    out
}

fn ema_values(values: &[f64], period: usize) -> Vec<f64> {
    if values.is_empty() {
        return Vec::new();
    }
    let k = 2.0 / (period as f64 + 1.0);
    let mut out = Vec::with_capacity(values.len());
    let mut prev = values[0];
    out.push(prev);
    for &v in &values[1..] {
        prev = v * k + prev * (1.0 - k);
        out.push(prev);
    }
    out
}

fn macd_values(values: &[f64]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let ema12 = ema_values(values, 12);
    let ema26 = ema_values(values, 26);
    let dif: Vec<f64> = ema12.iter().zip(ema26.iter()).map(|(a, b)| a - b).collect();
    let dea = ema_values(&dif, 9);
    let hist: Vec<f64> = dif
        .iter()
        .zip(dea.iter())
        .map(|(a, b)| (a - b) * 2.0)
        .collect();
    (dif, dea, hist)
}

fn rsi_values(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; values.len()];
    if values.len() <= period || period == 0 {
        return out;
    }
    let mut gain = 0.0;
    let mut loss = 0.0;
    for i in 1..=period {
        let d = values[i] - values[i - 1];
        if d >= 0.0 {
            gain += d;
        } else {
            loss -= d;
        }
    }
    let mut avg_gain = gain / period as f64;
    let mut avg_loss = loss / period as f64;
    let calc = |g: f64, l: f64| -> f64 {
        if l <= 1e-12 {
            100.0
        } else {
            100.0 - 100.0 / (1.0 + g / l)
        }
    };
    out[period] = Some(calc(avg_gain, avg_loss));
    for i in period + 1..values.len() {
        let d = values[i] - values[i - 1];
        let (g, l) = if d >= 0.0 { (d, 0.0) } else { (0.0, -d) };
        avg_gain = (avg_gain * (period as f64 - 1.0) + g) / period as f64;
        avg_loss = (avg_loss * (period as f64 - 1.0) + l) / period as f64;
        out[i] = Some(calc(avg_gain, avg_loss));
    }
    out
}

fn bollinger_values(
    values: &[f64],
    period: usize,
    k: f64,
) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let mid = sma_values(values, period);
    let mut upper = vec![None; values.len()];
    let mut lower = vec![None; values.len()];
    for i in 0..values.len() {
        let Some(m) = mid[i] else { continue };
        if i + 1 < period {
            continue;
        }
        let window = &values[i + 1 - period..=i];
        let var = window
            .iter()
            .map(|v| {
                let d = v - m;
                d * d
            })
            .sum::<f64>()
            / period as f64;
        let sd = var.sqrt();
        upper[i] = Some(m + k * sd);
        lower[i] = Some(m - k * sd);
    }
    (mid, upper, lower)
}

fn series_finite_range(series: &[(String, Vec<Option<f64>>, Color32)]) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (_, col, _) in series {
        for v in col.iter().flatten() {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        (0.0, 1.0)
    } else {
        (lo, hi)
    }
}

/// 通用时间序列折线图：支持图例、参考线（超买/超卖、零轴等）和首条曲线面积填充。
fn draw_time_series(
    ctx: &mut DrawCtx,
    labels: &[String],
    series: &[(String, Vec<Option<f64>>, Color32)],
    refs: &[(f64, &str)],
    filled: bool,
) {
    let mut top = ctx.content.top();
    if series.len() > 1 {
        let size = ctx.font_small();
        let mut x = ctx.content.left() + 2.0 * ctx.z;
        let y = ctx.content.top() + 7.0 * ctx.z;
        for (i, (name, _, _)) in series.iter().enumerate() {
            let sw = 7.0 * ctx.z;
            let w = sw + 4.0 * ctx.z + name.chars().count() as f32 * size * 0.95 + 8.0 * ctx.z;
            if x + w > ctx.content.right() {
                break;
            }
            ctx.rect(
                Rect::from_min_size(pos2(x, y - sw * 0.5), vec2(sw, sw)),
                1.5,
                Some(palette_color(i)),
                None,
            );
            ctx.text(
                pos2(x + sw + 3.0 * ctx.z, y),
                name.clone(),
                size,
                ctx.style.text,
                Align2::LEFT_CENTER,
            );
            x += w;
        }
        top += 14.0 * ctx.z;
    }
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = top - ctx.content.top() + 4.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let (mut lo, mut hi) = series_finite_range(series);
    for &(v, _) in refs {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let (lo, hi) = nice_range(lo, hi);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = labels.len().max(1);
    let x_of = |i: usize| -> f32 {
        if n <= 1 {
            plot.center().x
        } else {
            plot.left() + plot.width() * i as f32 / (n - 1) as f32
        }
    };
    // 参考线（如 RSI 70/30、布林带等辅助口径）
    for &(v, label) in refs {
        let y = y_of(plot, v, lo, hi);
        let color = ctx.style.text.gamma_multiply(0.35);
        ctx.line(
            vec![pos2(plot.left(), y), pos2(plot.right(), y)],
            1.0,
            color,
        );
        if !label.is_empty() {
            ctx.text(
                pos2(plot.right() - 2.0 * ctx.z, y - 2.0 * ctx.z),
                label,
                ctx.font_axis(),
                ctx.style.text.gamma_multiply(0.6),
                Align2::RIGHT_BOTTOM,
            );
        }
    }
    // X 轴标签
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for (i, label) in labels.iter().enumerate() {
        if i % step != 0 {
            continue;
        }
        ctx.text(
            pos2(x_of(i), plot.bottom() + 10.0 * ctx.z),
            label.clone(),
            ctx.font_axis(),
            axis_color,
            Align2::CENTER_CENTER,
        );
    }
    // 首条曲线面积填充
    if filled && !series.is_empty() {
        let color = series[0].2;
        let pts: Vec<Pos2> = series[0]
            .1
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|v| pos2(x_of(i), y_of(plot, v, lo, hi))))
            .collect();
        if pts.len() >= 2 {
            // 面积填充用逐段凸四边形近似，避免凹多边形在 epaint 凸填充下出错。
            for pair in pts.windows(2) {
                ctx.polygon(
                    vec![
                        pair[0],
                        pair[1],
                        pos2(pair[1].x, plot.bottom()),
                        pos2(pair[0].x, plot.bottom()),
                    ],
                    with_alpha(color, 55),
                    None,
                );
            }
        }
    }
    // 逐段折线（None 处断开）
    for (s, (_, col, _)) in series.iter().enumerate() {
        let color = palette_color(s);
        let mut seg: Vec<Pos2> = Vec::new();
        for (i, v) in col.iter().enumerate() {
            if let Some(v) = v {
                seg.push(pos2(x_of(i), y_of(plot, *v, lo, hi)));
            } else if !seg.is_empty() {
                if seg.len() >= 2 {
                    ctx.line(std::mem::take(&mut seg), 2.0 * ctx.z, color);
                } else {
                    if let Some(p) = seg.pop() {
                        ctx.circle(p, 2.0 * ctx.z, Some(color), None);
                    }
                }
            }
        }
        if seg.len() >= 2 {
            ctx.line(seg, 2.0 * ctx.z, color);
        } else if let Some(p) = seg.pop() {
            ctx.circle(p, 2.0 * ctx.z, Some(color), None);
        }
    }
}

fn draw_ohlc(ctx: &mut DrawCtx, data: &str) {
    let candles = match parse_candles(data) {
        Ok(c) => c,
        Err(e) => return ctx.message(&e),
    };
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = 6.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in &candles {
        lo = lo.min(c.low);
        hi = hi.max(c.high);
    }
    let (lo, hi) = nice_range(lo, hi);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = candles.len().max(1);
    let slot = plot.width() / n as f32;
    let tick = (slot * 0.32).clamp(1.5 * ctx.z, 6.0 * ctx.z);
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for (i, c) in candles.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let color = if c.close >= c.open {
            UP_COLOR
        } else {
            DOWN_COLOR
        };
        let yh = y_of(plot, c.high, lo, hi);
        let yl = y_of(plot, c.low, lo, hi);
        ctx.line(vec![pos2(cx, yh), pos2(cx, yl)], 1.4 * ctx.z, color);
        let yo = y_of(plot, c.open, lo, hi);
        let yc = y_of(plot, c.close, lo, hi);
        ctx.line(vec![pos2(cx - tick, yo), pos2(cx, yo)], 1.4 * ctx.z, color);
        ctx.line(vec![pos2(cx, yc), pos2(cx + tick, yc)], 1.4 * ctx.z, color);
        if i % step == 0 {
            ctx.text(
                pos2(cx, plot.bottom() + 10.0 * ctx.z),
                c.label.clone(),
                ctx.font_axis(),
                axis_color,
                Align2::CENTER_CENTER,
            );
        }
    }
}

fn draw_heikin_ashi(ctx: &mut DrawCtx, data: &str) {
    let candles = match parse_candles(data) {
        Ok(c) => c,
        Err(e) => return ctx.message(&e),
    };
    let mut ha: Vec<Candle> = Vec::with_capacity(candles.len());
    for (i, c) in candles.iter().enumerate() {
        let close = (c.open + c.high + c.low + c.close) / 4.0;
        let open = if i == 0 {
            (c.open + c.close) / 2.0
        } else {
            let prev = &ha[i - 1];
            (prev.open + prev.close) / 2.0
        };
        let high = c.high.max(open).max(close);
        let low = c.low.min(open).min(close);
        ha.push(Candle {
            label: c.label.clone(),
            open,
            high,
            low,
            close,
        });
    }
    draw_candle_series(ctx, &ha);
}

fn draw_renko(ctx: &mut DrawCtx, data: &str) {
    let (_, values) = match parse_close_series(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    if values.len() < 2 {
        return ctx.message("Renko 至少需要 2 个收盘价");
    }
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let brick = ((max - min) / 14.0).max(max.abs() * 0.005).max(1e-9);
    let mut bricks: Vec<(bool, f64, f64)> = Vec::new();
    let mut anchor = values[0];
    for &p in &values[1..] {
        loop {
            if p >= anchor + brick {
                bricks.push((true, anchor, anchor + brick));
                anchor += brick;
            } else if p <= anchor - brick {
                bricks.push((false, anchor - brick, anchor));
                anchor -= brick;
            } else {
                break;
            }
            if bricks.len() > 200 {
                break;
            }
        }
    }
    if bricks.is_empty() {
        return ctx.message("价格波动不足一个砖块，暂无砖块");
    }
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = 6.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let lo = bricks.iter().map(|b| b.1).fold(f64::INFINITY, f64::min);
    let hi = bricks.iter().map(|b| b.2).fold(f64::NEG_INFINITY, f64::max);
    let (lo, hi) = nice_range(lo, hi);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = bricks.len();
    let slot = plot.width() / n as f32;
    let bw = (slot * 0.82).max(1.0);
    for (i, &(up, low_p, high_p)) in bricks.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let top = y_of(plot, high_p, lo, hi);
        let bot = y_of(plot, low_p, lo, hi);
        ctx.rect(
            Rect::from_min_max(
                pos2(cx - bw * 0.5, top),
                pos2(cx + bw * 0.5, (bot - top).max(1.0) + top),
            ),
            1.5,
            Some(if up { UP_COLOR } else { DOWN_COLOR }),
            Some((1.0 * ctx.z, Color32::WHITE)),
        );
    }
    // 每块砖一个序号标签（最多显示 6 个）
    let step = x_label_step(n, plot.width(), ctx.z).max(n.div_ceil(6).max(1));
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for i in (0..n).step_by(step) {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        ctx.text(
            pos2(cx, plot.bottom() + 10.0 * ctx.z),
            format!("{}", i + 1),
            ctx.font_axis(),
            axis_color,
            Align2::CENTER_CENTER,
        );
    }
}

fn draw_area(ctx: &mut DrawCtx, data: &str) {
    let (labels, values) = match parse_close_series(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let series = vec![(
        "数值".to_string(),
        values.into_iter().map(Some).collect::<Vec<_>>(),
        palette_color(0),
    )];
    draw_time_series(ctx, &labels, &series, &[], true);
}

fn draw_volume(ctx: &mut DrawCtx, data: &str) {
    let bars = match parse_volume(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = 6.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let hi = bars.iter().map(|b| b.volume).fold(0.0_f64, f64::max);
    let (lo, hi) = nice_range(0.0, hi.max(1.0));
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = bars.len().max(1);
    let slot = plot.width() / n as f32;
    let bw = (slot * 0.62).max(1.0);
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for (i, b) in bars.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let top = y_of(plot, b.volume, lo, hi);
        let prev = if i > 0 { bars[i - 1].close } else { b.close };
        let color = if b.close >= prev {
            UP_COLOR
        } else {
            DOWN_COLOR
        };
        ctx.rect(
            Rect::from_min_max(pos2(cx - bw * 0.5, top), pos2(cx + bw * 0.5, plot.bottom())),
            1.0,
            Some(color),
            None,
        );
        if i % step == 0 {
            ctx.text(
                pos2(cx, plot.bottom() + 10.0 * ctx.z),
                b.label.clone(),
                ctx.font_axis(),
                axis_color,
                Align2::CENTER_CENTER,
            );
        }
    }
}

fn draw_macd(ctx: &mut DrawCtx, data: &str) {
    let (labels, values) = match parse_close_series(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let (dif, dea, hist) = macd_values(&values);
    if labels.is_empty() {
        return ctx.message("暂无数据");
    }
    // 图例
    let mut top = ctx.content.top();
    {
        let size = ctx.font_small();
        let y = ctx.content.top() + 7.0 * ctx.z;
        let names = [
            ("DIF", palette_color(0)),
            ("DEA", palette_color(1)),
            ("MACD", palette_color(2)),
        ];
        let mut x = ctx.content.left() + 2.0 * ctx.z;
        for (name, color) in names {
            let sw = 7.0 * ctx.z;
            ctx.rect(
                Rect::from_min_size(pos2(x, y - sw * 0.5), vec2(sw, sw)),
                1.5,
                Some(color),
                None,
            );
            ctx.text(
                pos2(x + sw + 3.0 * ctx.z, y),
                name,
                size,
                ctx.style.text,
                Align2::LEFT_CENTER,
            );
            x += sw + 4.0 * ctx.z + name.chars().count() as f32 * size * 0.95 + 8.0 * ctx.z;
        }
        top += 14.0 * ctx.z;
    }
    let (left, right, _, bottom) = ctx.plot_margins();
    let top_margin = top - ctx.content.top() + 4.0 * ctx.z;
    let content = ctx.content;
    let plot0 = Rect::from_min_max(
        pos2(content.left() + left, content.top() + top_margin),
        pos2(content.right() - right, content.bottom() - bottom),
    );
    if plot0.width() < 10.0 || plot0.height() < 10.0 {
        return;
    }
    let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
    for i in 0..dif.len() {
        lo = lo.min(dif[i]).min(dea[i]).min(hist[i]);
        hi = hi.max(dif[i]).max(dea[i]).max(hist[i]);
    }
    let (lo, hi) = nice_range(lo, hi);
    let plot = draw_axes(ctx, lo, hi, (left, right, top_margin, bottom));
    let n = labels.len();
    let slot = plot.width() / n.max(1) as f32;
    let x_of = |i: usize| -> f32 {
        if n <= 1 {
            plot.center().x
        } else {
            plot.left() + plot.width() * (i as f32 + 0.5) / n as f32
        }
    };
    let zero = y_of(plot, 0.0, lo, hi);
    ctx.line(
        vec![pos2(plot.left(), zero), pos2(plot.right(), zero)],
        1.0 * ctx.z,
        ctx.style.text.gamma_multiply(0.4),
    );
    let bw = (slot * 0.58).max(1.0);
    for i in 0..n {
        let cx = x_of(i);
        let y = y_of(plot, hist[i], lo, hi);
        let color = if hist[i] >= 0.0 { UP_COLOR } else { DOWN_COLOR };
        ctx.rect(
            Rect::from_min_max(
                pos2(cx - bw * 0.5, y.min(zero)),
                pos2(cx + bw * 0.5, y.max(zero).max(y.min(zero) + 1.0)),
            ),
            0.5,
            Some(color),
            None,
        );
    }
    let dif_pts: Vec<Pos2> = (0..n)
        .map(|i| pos2(x_of(i), y_of(plot, dif[i], lo, hi)))
        .collect();
    let dea_pts: Vec<Pos2> = (0..n)
        .map(|i| pos2(x_of(i), y_of(plot, dea[i], lo, hi)))
        .collect();
    ctx.line(dif_pts, 1.8 * ctx.z, palette_color(0));
    ctx.line(dea_pts, 1.8 * ctx.z, palette_color(1));
    let step = x_label_step(n, plot.width(), ctx.z);
    let axis_color = ctx.style.text.gamma_multiply(0.62);
    for (i, label) in labels.iter().enumerate() {
        if i % step != 0 {
            continue;
        }
        ctx.text(
            pos2(x_of(i), plot.bottom() + 10.0 * ctx.z),
            label.clone(),
            ctx.font_axis(),
            axis_color,
            Align2::CENTER_CENTER,
        );
    }
}

fn draw_rsi(ctx: &mut DrawCtx, data: &str) {
    let (labels, values) = match parse_close_series(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let rsi = rsi_values(&values, 14);
    if !rsi.iter().any(|v| v.is_some()) {
        return ctx.message("RSI 需要至少 15 个数据点");
    }
    let series = vec![("RSI(14)".to_string(), rsi, palette_color(0))];
    draw_time_series(
        ctx,
        &labels,
        &series,
        &[(0.0, ""), (30.0, "30"), (70.0, "70"), (100.0, "")],
        false,
    );
}

fn draw_bollinger(ctx: &mut DrawCtx, data: &str) {
    let (labels, values) = match parse_close_series(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let (mid, upper, lower) = bollinger_values(&values, 20, 2.0);
    if !mid.iter().any(|v| v.is_some()) {
        return ctx.message("布林带需要至少 20 个数据点");
    }
    let series = vec![
        (
            "收盘".to_string(),
            values.into_iter().map(Some).collect::<Vec<_>>(),
            palette_color(0),
        ),
        ("上轨".to_string(), upper, palette_color(1)),
        ("中轨".to_string(), mid, palette_color(2)),
        ("下轨".to_string(), lower, palette_color(3)),
    ];
    draw_time_series(ctx, &labels, &series, &[], false);
}

fn draw_ma(ctx: &mut DrawCtx, data: &str) {
    let (labels, values) = match parse_close_series(data) {
        Ok(v) => v,
        Err(e) => return ctx.message(&e),
    };
    let ma5 = sma_values(&values, 5);
    let ma10 = sma_values(&values, 10);
    let ma20 = sma_values(&values, 20);
    if !ma5.iter().any(|v| v.is_some()) {
        return ctx.message("均线需要至少 5 个数据点");
    }
    let series = vec![
        (
            "收盘".to_string(),
            values.into_iter().map(Some).collect::<Vec<_>>(),
            palette_color(0),
        ),
        ("MA5".to_string(), ma5, palette_color(1)),
        ("MA10".to_string(), ma10, palette_color(2)),
        ("MA20".to_string(), ma20, palette_color(3)),
    ];
    draw_time_series(ctx, &labels, &series, &[], false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ArchitectureStyle;

    fn style() -> ArchitectureStyle {
        ArchitectureStyle::default()
    }

    fn shapes_for(kind: ChartKind) -> Vec<ChartShape> {
        let chart = ArchChart::new(kind);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(380.0, 260.0));
        chart_shapes(&chart, rect, &style(), 1.0)
    }

    #[test]
    fn every_chart_kind_parses_default_data_and_draws() {
        for kind in ChartKind::ALL {
            let shapes = shapes_for(kind);
            assert!(
                shapes.len() > 3,
                "{} 默认数据应能画出多个图元，实际 {}",
                kind.label(),
                shapes.len()
            );
            assert!(
                !shapes.iter().any(|s| matches!(s, ChartShape::Text { text, .. } if text.contains("第 ") && text.contains("行"))),
                "{} 默认数据不应触发解析报错",
                kind.label()
            );
        }
    }

    #[test]
    fn every_kind_has_unique_stable_token() {
        let mut tokens: Vec<&str> = ChartKind::ALL.iter().map(|k| k.token()).collect();
        tokens.sort_unstable();
        let before = tokens.len();
        tokens.dedup();
        assert_eq!(tokens.len(), before);
        for kind in ChartKind::ALL {
            assert_eq!(ChartKind::from_token(kind.token()), Some(kind));
        }
    }

    #[test]
    fn invalid_data_shows_message_without_panicking() {
        for kind in ChartKind::ALL {
            let chart = ArchChart::with_data(kind, "空", "这不是,一个,有效的图");
            let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(380.0, 260.0));
            let shapes = chart_shapes(&chart, rect, &style(), 1.0);
            assert!(!shapes.is_empty(), "{} 坏数据也应画出提示", kind.label());
        }
    }

    #[test]
    fn default_sizes_are_reasonable() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(380.0, 260.0));
        for kind in ChartKind::ALL {
            let shapes = chart_shapes(&ArchChart::new(kind), rect, &style(), 1.0);
            for s in &shapes {
                if let ChartShape::Text { size, .. } = s {
                    assert!(
                        *size >= 4.0 && *size <= 40.0,
                        "{} 字号异常 {size}",
                        kind.label()
                    );
                }
            }
        }
    }

    #[test]
    fn financial_templates_cover_all_financial_kinds_and_draw() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(380.0, 260.0));
        let mut kinds: Vec<ChartKind> = FINANCIAL_TEMPLATES.iter().map(|t| t.kind).collect();
        kinds.sort_by_key(|k| k.token());
        let mut expected: Vec<ChartKind> = ChartKind::FINANCIAL.to_vec();
        expected.sort_by_key(|k| k.token());
        assert_eq!(kinds, expected);
        for template in FINANCIAL_TEMPLATES {
            assert!(!template.name.is_empty() && !template.summary.is_empty());
            let chart = template.chart();
            let shapes = chart_shapes(&chart, rect, &style(), 1.0);
            assert!(shapes.len() > 10, "模板 {} 应画出足够图元", template.name);
            assert!(
                !shapes.iter().any(|s| matches!(s, ChartShape::Text { text, .. } if text.contains("需要至少") || text.contains("暂无"))),
                "模板 {} 默认数据不应报错",
                template.name
            );
        }
    }

    #[test]
    fn moving_averages_and_indicators_are_finite() {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        let sma3 = sma_values(&values, 3);
        assert!(sma3[1].is_none());
        assert!((sma3[2].unwrap() - 2.0).abs() < 1e-9);
        assert!((sma3[9].unwrap() - 9.0).abs() < 1e-9);
        let ema = ema_values(&values, 3);
        assert_eq!(ema.len(), values.len());
        assert!(ema.iter().all(|v| v.is_finite()));
        let (dif, dea, hist) = macd_values(&values);
        assert!(dif.iter().all(|v| v.is_finite()));
        assert!(dea.iter().all(|v| v.is_finite()));
        assert!(hist.iter().all(|v| v.is_finite()));
        let (mid, upper, lower) = bollinger_values(&values, 5, 2.0);
        assert!(mid[4].is_some());
        assert!(upper[4].unwrap() > mid[4].unwrap());
        assert!(lower[4].unwrap() < mid[4].unwrap());
        // 单调上升序列 RSI 应为 100
        let rsi = rsi_values(&values, 5);
        assert!(rsi[..5].iter().all(|v| v.is_none()));
        assert!((rsi[5].unwrap() - 100.0).abs() < 1e-6);
    }
}
