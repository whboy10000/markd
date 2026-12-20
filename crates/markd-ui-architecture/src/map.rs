//! 原生矢量地图：世界 / 大洲 / 国家 / 中国省级 / 中国市级轮廓。
//!
//! 数据为离线简化后的经纬度（见 [`map_data`]），运行时按等距圆柱投影（经纬度线性映射）
//! 归一化到节点矩形内，填充用耳切法三角化成凸三角形，边界逐环描线；
//! 画布绘制与 SVG / PNG 导出共用同一份归一化几何，因此缩放与导出一致。

use crate::{ArchitectureStyle, ChartShape};
use egui::{Align2, Color32, Pos2, Rect, pos2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use map_data::{
    CHINA_ALL_REGIONS, CITY_MAPS, COUNTRIES, PROVINCE_REGIONS, RawRegion, WORLD_REGIONS,
};

/// 架构图节点上挂的地图：地图 id（见 [`map_catalog`]）。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchMap {
    pub map_id: String,
}

impl ArchMap {
    pub fn new(map_id: impl Into<String>) -> Self {
        Self {
            map_id: map_id.into(),
        }
    }
}

/// 地图分类（弹窗左侧四项）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MapCategory {
    World,
    Country,
    ChinaProvince,
    ChinaCity,
}

impl MapCategory {
    pub const ALL: [MapCategory; 4] = [
        MapCategory::World,
        MapCategory::Country,
        MapCategory::ChinaProvince,
        MapCategory::ChinaCity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::World => "世界",
            Self::Country => "国家",
            Self::ChinaProvince => "中国省份",
            Self::ChinaCity => "中国城市",
        }
    }
}

/// 地图选择器里的一个条目。
#[derive(Clone, Debug)]
pub struct MapEntry {
    pub id: String,
    pub name: String,
}

/// 各大洲（id 后缀, 中文名）。
pub const CONTINENTS: [(&str, &str); 7] = [
    ("asia", "亚洲"),
    ("africa", "非洲"),
    ("antarctica", "南极洲"),
    ("europe", "欧洲"),
    ("oceania", "大洋洲"),
    ("south_america", "南美洲"),
    ("north_america", "北美洲"),
];

fn catalog_for(category: MapCategory) -> Vec<MapEntry> {
    let mut out = Vec::new();
    match category {
        MapCategory::World => {
            out.push(MapEntry {
                id: "world".into(),
                name: "世界".into(),
            });
            for (key, name) in CONTINENTS {
                out.push(MapEntry {
                    id: format!("continent:{key}"),
                    name: name.into(),
                });
            }
        }
        MapCategory::Country => {
            for c in COUNTRIES {
                out.push(MapEntry {
                    id: format!("country:{}", c.id),
                    name: c.name.into(),
                });
            }
        }
        MapCategory::ChinaProvince => {
            out.push(MapEntry {
                id: "china".into(),
                name: "中国".into(),
            });
            for r in PROVINCE_REGIONS {
                out.push(MapEntry {
                    id: format!("province:{}", r.continent),
                    name: r.name.into(),
                });
            }
        }
        MapCategory::ChinaCity => {
            for c in CITY_MAPS {
                out.push(MapEntry {
                    id: format!("cities:{}", c.adcode),
                    name: format!("{}（{}）", c.name, c.suffix),
                });
            }
        }
    }
    out
}

/// 某分类下的选项（首次调用后缓存，供弹窗逐帧取用）。
pub fn map_catalog(category: MapCategory) -> &'static [MapEntry] {
    static CACHE: OnceLock<Mutex<HashMap<MapCategory, &'static [MapEntry]>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().unwrap();
    if let Some(list) = guard.get(&category) {
        return list;
    }
    let list: &'static [MapEntry] = Box::leak(catalog_for(category).into_boxed_slice());
    guard.insert(category, list);
    list
}

/// 根据地图 id 查找显示名称。
pub fn map_display_name(map_id: &str) -> String {
    for cat in MapCategory::ALL {
        if let Some(entry) = map_catalog(cat).iter().find(|e| e.id == map_id) {
            return entry.name.clone();
        }
    }
    map_id.to_string()
}

fn resolve_regions(map_id: &str) -> Option<Vec<&'static RawRegion>> {
    if map_id == "world" {
        return Some(WORLD_REGIONS.iter().collect());
    }
    if let Some(key) = map_id.strip_prefix("continent:") {
        let filtered: Vec<_> = WORLD_REGIONS
            .iter()
            .filter(|r| r.continent == key)
            .collect();
        return (!filtered.is_empty()).then_some(filtered);
    }
    if let Some(code) = map_id.strip_prefix("country:") {
        let country = COUNTRIES.iter().find(|c| c.id == code)?;
        return Some(vec![&WORLD_REGIONS[country.region_index]]);
    }
    if map_id == "china" {
        return Some(CHINA_ALL_REGIONS.iter().collect());
    }
    if let Some(code) = map_id.strip_prefix("province:") {
        let r = PROVINCE_REGIONS.iter().find(|r| r.continent == code)?;
        return Some(vec![r]);
    }
    if let Some(code) = map_id.strip_prefix("cities:") {
        let adcode: u32 = code.parse().ok()?;
        let cm = CITY_MAPS.iter().find(|c| c.adcode == adcode)?;
        return Some(cm.regions.iter().collect());
    }
    None
}

pub(crate) struct PreparedRegion {
    /// 归一化坐标（x、y 均在 0..1）的填充三角形。
    pub(crate) triangles: Vec<[[f32; 2]; 3]>,
    /// 归一化坐标的轮廓环。
    pub(crate) rings: Vec<Vec<[f32; 2]>>,
}

pub(crate) struct PreparedMap {
    pub(crate) regions: Vec<PreparedRegion>,
    /// 经度跨度 / 纬度跨度，用于确定节点初始宽高比。
    pub(crate) aspect: f32,
}

fn signed_area(pts: &[[f32; 2]]) -> f32 {
    let mut sum = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn point_in_triangle(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let d1 = cross(a, b, p);
    let d2 = cross(b, c, p);
    let d3 = cross(c, a, p);
    let has_neg = d1 < -1e-7 || d2 < -1e-7 || d3 < -1e-7;
    let has_pos = d1 > 1e-7 || d2 > 1e-7 || d3 > 1e-7;
    !(has_neg && has_pos)
}

/// 耳切法三角化简单多边形（凹多边形拆成凸三角形），返回三角形顶点坐标。
fn triangulate(ring: &[[f32; 2]]) -> Vec<[[f32; 2]; 3]> {
    let mut pts: Vec<[f32; 2]> = ring.to_vec();
    // 去掉连续重复点。
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    if pts.len() > 1 {
        let first = pts[0];
        let last = *pts.last().unwrap();
        if (first[0] - last[0]).abs() < 1e-6 && (first[1] - last[1]).abs() < 1e-6 {
            pts.pop();
        }
    }
    if pts.len() < 3 {
        return Vec::new();
    }
    if signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    let mut idx: Vec<usize> = (0..pts.len()).collect();
    let mut tris = Vec::new();
    let mut guard = 0usize;
    while idx.len() > 3 && guard < idx.len() * 4 + 16 {
        guard += 1;
        let n = idx.len();
        let mut clipped = false;
        for i in 0..n {
            let ia = idx[(i + n - 1) % n];
            let ib = idx[i];
            let ic = idx[(i + 1) % n];
            let a = pts[ia];
            let b = pts[ib];
            let c = pts[ic];
            if cross(a, b, c) <= 1e-7 {
                continue; // 凹点或共线点
            }
            let mut inside = false;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if point_in_triangle(pts[j], a, b, c) {
                    inside = true;
                    break;
                }
            }
            if inside {
                continue;
            }
            tris.push([a, b, c]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            // 退化多边形：跳过当前顶点继续，避免死循环。
            idx.remove(0);
        }
    }
    if idx.len() == 3 {
        let a = pts[idx[0]];
        let b = pts[idx[1]];
        let c = pts[idx[2]];
        if cross(a, b, c).abs() > 1e-7 {
            tris.push([a, b, c]);
        }
    }
    tris
}

fn prepare_map(map_id: &str) -> Option<PreparedMap> {
    let regions = resolve_regions(map_id)?;
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for r in &regions {
        for ring in r.rings {
            for pair in ring.chunks_exact(2) {
                min_x = min_x.min(pair[0]);
                max_x = max_x.max(pair[0]);
                min_y = min_y.min(pair[1]);
                max_y = max_y.max(pair[1]);
            }
        }
    }
    if !min_x.is_finite() || max_x <= min_x || max_y <= min_y {
        return None;
    }
    let span_x = max_x - min_x;
    let span_y = max_y - min_y;
    let mut prepared_regions = Vec::new();
    for r in regions {
        let mut rings_norm: Vec<Vec<[f32; 2]>> = Vec::new();
        for ring in r.rings {
            let mut pts = Vec::with_capacity(ring.len() / 2);
            for pair in ring.chunks_exact(2) {
                let x = (pair[0] - min_x) / span_x;
                let y = (max_y - pair[1]) / span_y;
                pts.push([x, y]);
            }
            if pts.len() >= 3 {
                rings_norm.push(pts);
            }
        }
        if rings_norm.is_empty() {
            continue;
        }
        let mut triangles = Vec::new();
        for ring in &rings_norm {
            triangles.extend(triangulate(ring));
        }
        prepared_regions.push(PreparedRegion {
            triangles,
            rings: rings_norm,
        });
    }
    if prepared_regions.is_empty() {
        return None;
    }
    Some(PreparedMap {
        regions: prepared_regions,
        aspect: (span_x / span_y).max(0.05),
    })
}

pub(crate) fn prepared_map(map_id: &str) -> Option<Arc<PreparedMap>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<PreparedMap>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(m) = cache.lock().unwrap().get(map_id) {
        return Some(m.clone());
    }
    let map = Arc::new(prepare_map(map_id)?);
    cache
        .lock()
        .unwrap()
        .insert(map_id.to_string(), map.clone());
    Some(map)
}

/// 地图节点的初始尺寸：按轮廓宽高比决定，最长边 420，短边不小于 200。
pub fn map_node_size(map_id: &str) -> (f32, f32) {
    let aspect = prepared_map(map_id).map(|m| m.aspect).unwrap_or(1.5);
    if aspect >= 1.0 {
        let w = 420.0;
        let h = (w / aspect).clamp(190.0, 420.0);
        (w, h)
    } else {
        let h = 420.0;
        let w = (h * aspect).clamp(190.0, 420.0);
        (w, h)
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        255,
    )
}

fn legend_color(t: f32) -> Color32 {
    // 自上而下：黄 → 绿 → 青 → 蓝 → 紫（与效果图的「高/低」色带一致）。
    let stops = [
        (0.0, Color32::from_rgb(0xF2, 0xE2, 0x35)),
        (0.25, Color32::from_rgb(0x6F, 0xD8, 0x4A)),
        (0.5, Color32::from_rgb(0x2B, 0xC8, 0xE0)),
        (0.75, Color32::from_rgb(0x2E, 0x5B, 0xF0)),
        (1.0, Color32::from_rgb(0x7A, 0x36, 0xD8)),
    ];
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            return mix(c0, c1, (t - t0) / (t1 - t0));
        }
    }
    stops[stops.len() - 1].1
}

/// 地图配色：浅灰填充 + 深灰边界，随主题明暗自适应。
fn map_colors(style: &ArchitectureStyle) -> (Color32, Color32) {
    let fill = mix(style.background, style.text, 0.11);
    let stroke = mix(style.background, style.text, 0.38);
    (fill, stroke)
}

fn project_point(rect: Rect, pad: f32, p: [f32; 2]) -> Pos2 {
    let inner = rect.shrink(pad);
    pos2(
        inner.left() + p[0] * inner.width(),
        inner.top() + p[1] * inner.height(),
    )
}

/// 在目标矩形内绘制地图轮廓与左侧「高/低」渐变图例。
pub fn map_shapes(
    map_id: &str,
    rect: Rect,
    style: &ArchitectureStyle,
    zoom: f32,
) -> Vec<ChartShape> {
    let mut shapes = Vec::new();
    let Some(map) = prepared_map(map_id) else {
        return shapes;
    };
    let z = zoom.clamp(0.35, 2.5);
    let pad = 8.0 * z;
    let inner = rect.shrink(pad);
    if inner.width() < 24.0 || inner.height() < 24.0 {
        return shapes;
    }
    let (fill, stroke) = map_colors(style);
    let stroke_w = (1.0 * z).clamp(0.6, 2.0);
    for region in &map.regions {
        for tri in &region.triangles {
            let pts: Vec<Pos2> = tri.iter().map(|p| project_point(rect, pad, *p)).collect();
            shapes.push(ChartShape::Polygon {
                points: pts,
                fill,
                stroke: None,
            });
        }
        for ring in &region.rings {
            let pts: Vec<Pos2> = ring.iter().map(|p| project_point(rect, pad, *p)).collect();
            if pts.len() >= 2 {
                shapes.push(ChartShape::Polyline {
                    points: pts,
                    stroke: (stroke_w, stroke),
                });
            }
        }
    }
    let label_color = mix(style.background, style.text, 0.72);
    if let Some(legend) = legend_shapes(rect, z, label_color) {
        shapes.extend(legend);
    }
    shapes
}

fn legend_shapes(rect: Rect, z: f32, text_color: Color32) -> Option<Vec<ChartShape>> {
    let bar_h = (52.0 * z).clamp(36.0, 90.0);
    let bar_w = (4.0 * z).clamp(3.0, 6.0);
    if rect.height() < bar_h + 30.0 {
        return None;
    }
    let x = rect.left() + 10.0 * z;
    let y_top = rect.top() + (rect.height() - bar_h) * 0.58;
    let steps = 18;
    let mut out = Vec::new();
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let seg = Rect::from_min_max(
            pos2(x, y_top + bar_h * t0),
            pos2(x + bar_w, y_top + bar_h * t1 + 0.5),
        );
        out.push(ChartShape::Rect {
            rect: seg,
            radius: 0.0,
            fill: Some(legend_color((t0 + t1) * 0.5)),
            stroke: None,
        });
    }
    let label_size = (7.5 * z).clamp(6.0, 11.0);
    out.push(ChartShape::Text {
        pos: pos2(x + bar_w * 0.5, y_top - 4.0 * z),
        text: "高".to_string(),
        size: label_size,
        color: text_color,
        align: Align2::CENTER_BOTTOM,
    });
    out.push(ChartShape::Text {
        pos: pos2(x + bar_w * 0.5, y_top + bar_h + 4.0 * z),
        text: "低".to_string(),
        size: label_size,
        color: text_color,
        align: Align2::CENTER_TOP,
    });
    Some(out)
}

fn svg_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// 导出 SVG 片段（地图轮廓 + 图例），坐标系与 `to_svg` 的世界坐标一致。
pub(crate) fn map_svg(map_id: &str, rect: Rect, style: &ArchitectureStyle) -> String {
    let mut out = Vec::new();
    let Some(map) = prepared_map(map_id) else {
        return String::new();
    };
    let pad = 8.0;
    let (fill, stroke) = map_colors(style);
    let fill_hex = svg_hex(fill);
    let stroke_hex = svg_hex(stroke);
    for region in &map.regions {
        for ring in &region.rings {
            if ring.len() < 3 {
                continue;
            }
            let mut d = String::new();
            for (i, p) in ring.iter().enumerate() {
                let pos = project_point(rect, pad, *p);
                if i == 0 {
                    d.push_str(&format!("M{:.1},{:.1}", pos.x, pos.y));
                } else {
                    d.push_str(&format!("L{:.1},{:.1}", pos.x, pos.y));
                }
            }
            d.push('Z');
            out.push(format!(
                "<path d=\"{d}\" fill=\"{fill_hex}\" fill-rule=\"evenodd\" stroke=\"{stroke_hex}\" stroke-width=\"1\" stroke-linejoin=\"round\"/>"
            ));
        }
    }
    if let Some(legend) = legend_shapes(rect, 1.0, mix(style.background, style.text, 0.72)) {
        for shape in legend {
            match shape {
                ChartShape::Rect {
                    rect,
                    fill: Some(c),
                    ..
                } => {
                    out.push(format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\"/>",
                        rect.left(), rect.top(), rect.width(), rect.height(), svg_hex(c)
                    ));
                }
                ChartShape::Text {
                    pos,
                    text,
                    size,
                    color,
                    align,
                } => {
                    let (anchor, baseline) = if align == Align2::CENTER_BOTTOM {
                        ("middle", "auto")
                    } else {
                        ("middle", "hanging")
                    };
                    out.push(format!(
                        "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{size:.1}\" fill=\"{}\" text-anchor=\"{anchor}\" dominant-baseline=\"{baseline}\">{}</text>",
                        pos.x, pos.y, svg_hex(color), text
                    ));
                }
                _ => {}
            }
        }
    }
    out.join("")
}

mod map_data;
