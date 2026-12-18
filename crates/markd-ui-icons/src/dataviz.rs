//! 多色 SVG 图库，分两条路径：
//!
//! - 32 个 data-viz 图表 + 1 个宽幅甘特图：编译期嵌入原始字节，首次显示时用 resvg
//!   栅格化并按 (名称, 分辨率) 缓存（上限 48，FIFO 淘汰）。
//! - 293 个 AWS 云服务图标 + 57 个网络拓扑图标：`colored_atlas` 在编译期把它们
//!   预栅格化成一张图集，运行时零解析、零栅格化、零淘汰——侧栏每帧画 350 个
//!   图标也只是 350 次 UV 采样，拖动时不会因缓存抖动而卡顿。
//!
//! 与 BPMN 单色图集不同，这些图标有固定配色与文字标签，不能做 currentColor→白
//! 的掩码处理。两条路径共用 `DataVizCache::paint_fit` 这一个入口。
//!
//! 普通图表接近正方形，栅格化成 px×px 纹理后取窄边铺放；甘特图是约 2:1 的宽幅图，
//! 走 `is_wide_svg` 分支栅格化成 px×(px/aspect)，再按内容宽高比铺满目标框，
//! 否则文字会被压到不可读。两条分支共用同一套缓存。
//!
//! 分辨率量化到 2 的幂 + FIFO 淘汰，避免纹理数量爆炸。

use egui::{Color32, Painter, Rect, TextureHandle, TextureOptions, pos2, vec2};
use std::collections::HashMap;

/// 数据可视化图表清单：(token 名, 中文显示名, 文件名)。顺序稳定，作为序号表。
pub const DATAVIZ: &[(&str, &str, &str)] = &[
    ("bar", "条形图", "bar.svg"),
    ("stacked-bar", "堆叠条形图", "stacked-bar.svg"),
    ("stacked-bar-100", "百分比堆叠条形图", "stacked-bar-100.svg"),
    ("grouped-bar", "分组条形图", "grouped-bar.svg"),
    ("column", "柱状图", "column.svg"),
    ("stacked-column", "堆叠柱状图", "stacked-column.svg"),
    (
        "stacked-column-100",
        "百分比堆叠柱状图",
        "stacked-column-100.svg",
    ),
    ("grouped-column", "分组柱状图", "grouped-column.svg"),
    ("line", "折线图", "line.svg"),
    ("line-2", "多系列折线图", "line-2.svg"),
    ("area", "面积图", "area.svg"),
    ("stacked-area", "堆叠面积图", "stacked-area.svg"),
    (
        "stacked-area-100",
        "百分比堆叠面积图",
        "stacked-area-100.svg",
    ),
    ("theme-river", "主题河流图", "theme-river.svg"),
    ("scatter", "散点图", "scatter.svg"),
    ("bubble", "气泡图", "bubble.svg"),
    ("heatmap", "矩阵热力图", "heatmap.svg"),
    ("calendar-heatmap", "日历热力图", "calendar-heatmap.svg"),
    ("treemap", "树状图", "treemap.svg"),
    ("waterfall", "瀑布图", "waterfall.svg"),
    ("dot-plot", "点图", "dot-plot.svg"),
    ("dot-plot-multi", "多列点图", "dot-plot-multi.svg"),
    ("dot-plot-jitter", "抖动点图", "dot-plot-jitter.svg"),
    ("histogram", "直方图", "histogram.svg"),
    ("population-pyramid", "人口金字塔", "population-pyramid.svg"),
    ("density", "密度图", "density.svg"),
    ("box-whisker", "箱线图", "box-whisker.svg"),
    ("violin", "小提琴图", "violin.svg"),
    ("pie", "饼图", "pie.svg"),
    ("donut", "圆环图", "donut.svg"),
    ("coxcomb", "南丁格尔玫瑰图", "coxcomb.svg"),
    ("radar", "雷达图", "radar.svg"),
];

/// 甘特图库（ferminrp/gantt.excalidrawlib，MIT）：1 个宽幅 SVG，单独分类而非塞进 32 图表。
pub const GANTT: &[(&str, &str, &str)] = &[("gantt", "甘特图", "gantt.svg")];

/// 编译期嵌入：把每个 SVG 字节与 (name, file) 关联。
/// 用宏展开生成静态数组，零运行时文件访问。
macro_rules! embed_dataviz {
    ($( ($name:expr, $cn:expr, $file:expr) ),* $(,)?) => {
        /// 按 token 名取原始 SVG 字节；未知名称返回 None。
        pub fn dataviz_svg_bytes(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../../../assets/dataviz-icons/", $file))),)*
                _ => None,
            }
        }
        /// token 名 → 稳定序号；未知名称返回 None。
        pub fn dataviz_index(name: &str) -> Option<usize> {
            match name {
                $($name => Some(DATAVIZ.iter().position(|(n, _, _)| *n == $name).unwrap()),)*
                _ => None,
            }
        }
    };
}
embed_dataviz!(
    ("bar", "条形图", "bar.svg"),
    ("stacked-bar", "堆叠条形图", "stacked-bar.svg"),
    ("stacked-bar-100", "百分比堆叠条形图", "stacked-bar-100.svg"),
    ("grouped-bar", "分组条形图", "grouped-bar.svg"),
    ("column", "柱状图", "column.svg"),
    ("stacked-column", "堆叠柱状图", "stacked-column.svg"),
    (
        "stacked-column-100",
        "百分比堆叠柱状图",
        "stacked-column-100.svg"
    ),
    ("grouped-column", "分组柱状图", "grouped-column.svg"),
    ("line", "折线图", "line.svg"),
    ("line-2", "多系列折线图", "line-2.svg"),
    ("area", "面积图", "area.svg"),
    ("stacked-area", "堆叠面积图", "stacked-area.svg"),
    (
        "stacked-area-100",
        "百分比堆叠面积图",
        "stacked-area-100.svg"
    ),
    ("theme-river", "主题河流图", "theme-river.svg"),
    ("scatter", "散点图", "scatter.svg"),
    ("bubble", "气泡图", "bubble.svg"),
    ("heatmap", "矩阵热力图", "heatmap.svg"),
    ("calendar-heatmap", "日历热力图", "calendar-heatmap.svg"),
    ("treemap", "树状图", "treemap.svg"),
    ("waterfall", "瀑布图", "waterfall.svg"),
    ("dot-plot", "点图", "dot-plot.svg"),
    ("dot-plot-multi", "多列点图", "dot-plot-multi.svg"),
    ("dot-plot-jitter", "抖动点图", "dot-plot-jitter.svg"),
    ("histogram", "直方图", "histogram.svg"),
    ("population-pyramid", "人口金字塔", "population-pyramid.svg"),
    ("density", "密度图", "density.svg"),
    ("box-whisker", "箱线图", "box-whisker.svg"),
    ("violin", "小提琴图", "violin.svg"),
    ("pie", "饼图", "pie.svg"),
    ("donut", "圆环图", "donut.svg"),
    ("coxcomb", "南丁格尔玫瑰图", "coxcomb.svg"),
    ("radar", "雷达图", "radar.svg"),
);

macro_rules! embed_gantt {
    ($( ($name:expr, $cn:expr, $file:expr) ),* $(,)?) => {
        /// 按 token 名取甘特图 SVG 字节；未知名称返回 None。
        pub fn gantt_svg_bytes(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../../../assets/gantt-icons/", $file))),)*
                _ => None,
            }
        }
    };
}
embed_gantt!(("gantt", "甘特图", "gantt.svg"));

/// 宽幅图表：按内容宽高比铺放，且目标框的宽边（而非窄边）决定栅格化分辨率。
pub fn is_wide_svg(name: &str) -> bool {
    gantt_svg_bytes(name).is_some()
}

/// 按 token 名取甘特图中文显示名。
pub fn gantt_cn(name: &str) -> Option<&'static str> {
    GANTT
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, cn, _)| *cn)
}

/// 按 token 名取中文显示名。
pub fn dataviz_cn(name: &str) -> Option<&'static str> {
    DATAVIZ
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, cn, _)| *cn)
}

/// 矢量纹理的最小 / 最大分辨率（2 的幂），缓存上限。
const MIN_PX: u32 = 128;
const MAX_PX: u32 = 2048;
const CACHE_LIMIT: usize = 48;

/// 把物理像素边长量化到合法的矢量分辨率。
pub fn vector_resolution(physical_side: f32) -> u32 {
    let min = physical_side.max(MIN_PX as f32).ceil() as u32;
    min.next_power_of_two().clamp(MIN_PX, MAX_PX)
}

#[derive(Clone)]
struct CachedTexture {
    handle: TextureHandle,
    /// 内容包围盒宽高比；宽幅图表按此比例铺放，普通图表纹理本身是正方形。
    aspect: f32,
}

/// 多色 SVG 的纹理缓存：按 (名称, 分辨率) 存，FIFO 淘汰。
#[derive(Default)]
pub struct DataVizCache {
    textures: HashMap<(String, u32), CachedTexture>,
    order: Vec<(String, u32)>,
    /// aws3/networks 彩色图集纹理：惰性上传一次，之后每帧只有 UV 采样。
    colored: Option<TextureHandle>,
}

impl DataVizCache {
    fn texture(&mut self, ctx: &egui::Context, name: &str, px: u32) -> Option<CachedTexture> {
        let key = (name.to_string(), px);
        if let Some(h) = self.textures.get(&key) {
            return Some(h.clone());
        }
        let wide = is_wide_svg(name);
        let svg = if wide {
            gantt_svg_bytes(name)
        } else {
            dataviz_svg_bytes(name)
                .or_else(|| crate::aws3::aws3_svg_bytes(name))
                .or_else(|| crate::networks::networks_svg_bytes(name))
        }?;
        let cached = rasterize(ctx, svg, px, name, wide)?;
        if self.textures.len() >= CACHE_LIMIT
            && let Some(old) = self.order.first().cloned()
        {
            self.textures.remove(&old);
            self.order.remove(0);
        }
        self.textures.insert(key.clone(), cached.clone());
        self.order.push(key);
        Some(cached)
    }

    /// 把图表按内容等比铺进 `rect`（保持长宽比居中）。
    /// 普通图表取窄边；宽幅图表（甘特图）取宽边并按内容宽高比铺放。
    /// 保留原始配色，tint 传白色；名称未知时静默返回 false。
    pub fn paint_fit(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        rect: Rect,
        name: &str,
    ) -> bool {
        // aws3/networks 的 350 个小图标在编译期彩色图集里：一次纹理上传 + UV 采样，
        // 不进下面的按需栅格化与 FIFO 淘汰，拖动侧栏/画布时零重画。
        if crate::colored_atlas::paint(&mut self.colored, ctx, painter, rect, name) {
            return true;
        }
        let wide = is_wide_svg(name);
        if !wide
            && dataviz_svg_bytes(name).is_none()
            && crate::aws3::aws3_svg_bytes(name).is_none()
            && crate::networks::networks_svg_bytes(name).is_none()
        {
            return false;
        }
        let physical = if wide {
            rect.width()
        } else {
            rect.width().min(rect.height())
        } * ctx.pixels_per_point();
        let px = vector_resolution(physical);
        let Some(cached) = self.texture(ctx, name, px) else {
            return false;
        };
        let target = if wide {
            let aspect = cached.aspect.max(0.01);
            let mut w = rect.width();
            let mut h = w / aspect;
            if h > rect.height() {
                h = rect.height();
                w = h * aspect;
            }
            Rect::from_center_size(rect.center(), vec2(w, h))
        } else {
            let side = rect.width().min(rect.height());
            Rect::from_center_size(rect.center(), vec2(side, side))
        };
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(cached.handle.id(), target, uv, Color32::WHITE);
        true
    }

    /// 当前缓存纹理数（测试 / 诊断）。
    pub fn cache_len(&self) -> usize {
        self.textures.len()
    }
}

/// 用 resvg 把原始 SVG 栅格化，按内容包围盒等比铺满目标纹理（留呼吸边距）。
/// 普通图表目标是 px×px；宽幅图表目标是 px×(px/aspect)，避免上下大片留白。
/// 与审查用 SVG 不同：这里保留 fill/stroke 原色，不做 currentColor 替换。
fn rasterize(
    ctx: &egui::Context,
    svg: &[u8],
    px: u32,
    name: &str,
    wide: bool,
) -> Option<CachedTexture> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let bbox = tree.root().abs_bounding_box();
    let canvas = tree.size();
    let (bw, bh) = if bbox.width() > 0.5 && bbox.height() > 0.5 {
        (bbox.width(), bbox.height())
    } else {
        (canvas.width(), canvas.height())
    };
    let (out_w, out_h) = if wide {
        let h = (px as f32 * bh / bw).round().max(1.0) as u32;
        (px, h)
    } else {
        (px, px)
    };
    let mut pixmap = resvg::tiny_skia::Pixmap::new(out_w, out_h)?;
    let fit = if wide {
        px as f32 * 0.96 / bw
    } else {
        px as f32 * 0.92 / bw.max(bh)
    };
    let cx = if bbox.width() > 0.5 {
        bbox.x() + bw / 2.0
    } else {
        canvas.width() / 2.0
    };
    let cy = if bbox.height() > 0.5 {
        bbox.y() + bh / 2.0
    } else {
        canvas.height() / 2.0
    };
    let ts = resvg::tiny_skia::Transform::from_scale(fit, fit)
        .post_translate(out_w as f32 / 2.0 - cx * fit, out_h as f32 / 2.0 - cy * fit);
    resvg::render(&tree, ts, &mut pixmap.as_mut());
    let image =
        egui::ColorImage::from_rgba_premultiplied([out_w as usize, out_h as usize], pixmap.data());
    Some(CachedTexture {
        handle: ctx.load_texture(
            format!("dataviz:{name}:{px}"),
            image,
            TextureOptions::LINEAR,
        ),
        aspect: bw / bh,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_32_dataviz_embedded() {
        assert_eq!(DATAVIZ.len(), 32);
        for (name, _, _) in DATAVIZ {
            assert!(dataviz_svg_bytes(name).is_some(), "缺少嵌入的 SVG: {name}");
            assert!(dataviz_index(name).is_some(), "缺少序号: {name}");
            assert!(dataviz_cn(name).is_some(), "缺少中文名: {name}");
        }
    }

    #[test]
    fn gantt_embedded_as_wide_svg() {
        assert_eq!(GANTT.len(), 1);
        for (name, cn, _) in GANTT {
            assert!(
                gantt_svg_bytes(name).is_some(),
                "缺少嵌入的甘特图 SVG: {name}"
            );
            assert_eq!(gantt_cn(name), Some(*cn));
            assert!(is_wide_svg(name), "甘特图应走宽幅铺放分支");
        }
        assert!(!is_wide_svg("bar"));
        assert!(gantt_svg_bytes("bar").is_none());
        assert!(gantt_cn("bar").is_none());
    }

    #[test]
    fn atlas_icons_bypass_rasterization_cache() {
        // 图集图标只做 UV 采样，绝不能进逐张栅格化缓存；否则 350 个图标
        // 会不断淘汰重画，正是拖动时卡顿的根因。
        let ctx = egui::Context::default();
        let painter = egui::Painter::new(
            ctx.clone(),
            egui::LayerId::background(),
            egui::Rect::EVERYTHING,
        );
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(46.0, 42.0));
        let mut cache = DataVizCache::default();
        for (name, _, _) in crate::aws3::AWS3
            .iter()
            .chain(crate::networks::NETWORKS.iter())
        {
            assert!(
                cache.paint_fit(&ctx, &painter, rect, name),
                "绘制失败: {name}"
            );
        }
        assert_eq!(cache.cache_len(), 0, "350 个图集图标不应触发任何逐张栅格化");
    }

    #[test]
    fn unknown_dataviz_returns_none() {
        assert!(dataviz_svg_bytes("no-such-chart").is_none());
        assert!(dataviz_index("no-such-chart").is_none());
    }

    #[test]
    fn vector_resolution_is_power_of_two_and_clamped() {
        assert_eq!(vector_resolution(10.0), 128);
        assert_eq!(vector_resolution(200.0), 256);
        assert_eq!(vector_resolution(99999.0), 2048);
    }
}
