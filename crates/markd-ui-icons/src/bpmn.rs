//! BPMN 图标图集：编译期预光栅化为主，大尺寸按需矢量重绘为兜底。
//!
//! `build.rs` 把 `assets/bpmn-icons` 下 112 个 SVG 渲染成一张白色 RGBA 图集，
//! 常见尺寸只做一次纹理上传（首次用到时），之后每次绘制都是一次带 UV + tint 的
//!  GPU 采样——零解析、零栅格化、零解码。白色掩码配合 tint 跟随主题色。
//!
//! 当显示尺寸超过图集单元分辨率（96px，按 pixels_per_point 换算）时，图集放大会糊，
//! 此时按需用 resvg 矢量重绘到量化分辨率并缓存。量化到 2 的幂 + FIFO 淘汰，
//! 避免纹理爆炸。两条路径都输出白色掩码，主题色行为一致。

use egui::{Color32, Painter, Rect, TextureHandle, TextureId, TextureOptions, pos2, vec2};
use std::collections::HashMap;

// build.rs 生成的名称表 / UV 表 / 图集字节 / 原始 SVG 字节查找表。
include!(concat!(env!("OUT_DIR"), "/bpmn_atlas.rs"));

/// 矢量兜底的最小 / 最大分辨率（2 的幂），以及纹理缓存上限。
const VECTOR_MIN_PX: u32 = 128;
const VECTOR_MAX_PX: u32 = 2048;
const VECTOR_CACHE_LIMIT: usize = 48;

/// 判断按物理像素计的显示边长是否需要矢量重绘（超过图集单元分辨率）。
/// 单独成函数便于单测，不依赖 egui Context。
pub fn needs_vector(physical_side: f32) -> bool {
    physical_side > BPMN_CELL as f32
}

/// 把物理像素边长量化到合法的矢量分辨率（2 的幂，clamp 到 [128, 2048]）。
pub fn vector_resolution(physical_side: f32) -> u32 {
    let min = physical_side.max(VECTOR_MIN_PX as f32).ceil() as u32;
    min.next_power_of_two().clamp(VECTOR_MIN_PX, VECTOR_MAX_PX)
}

/// 图集纹理缓存 + 按需矢量重绘缓存。与 `IconCache` 分开管理。
#[derive(Default)]
pub struct BpmnAtlas {
    texture: Option<TextureHandle>,
    /// (图标名, 分辨率) → 矢量纹理；插入顺序用于 FIFO 淘汰。
    vector_textures: HashMap<(String, u32), TextureHandle>,
    vector_order: Vec<(String, u32)>,
}

impl BpmnAtlas {
    /// 取（惰性创建）图集纹理句柄。
    pub fn texture(&mut self, ctx: &egui::Context) -> TextureHandle {
        if let Some(t) = &self.texture {
            return t.clone();
        }
        let image = egui::ColorImage::from_rgba_premultiplied(
            [BPMN_ATLAS_W as usize, BPMN_ATLAS_H as usize],
            BPMN_ATLAS_RGBA,
        );
        let handle = ctx.load_texture("bpmn-atlas", image, TextureOptions::LINEAR);
        self.texture = Some(handle.clone());
        handle
    }

    /// 取图集纹理 id，供 `Painter::image` 使用（不需要纹理句柄所有权）。
    pub fn texture_id(&mut self, ctx: &egui::Context) -> TextureId {
        self.texture(ctx).id()
    }

    /// 把某个 BPMN 图标画到 `rect`，用 `tint` 上色。
    /// 名称不存在时静默返回 `false`（不画任何东西）。
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        rect: Rect,
        name: &str,
        tint: Color32,
    ) -> bool {
        let Some(index) = bpmn_index(name) else {
            return false;
        };
        self.paint_index(ctx, painter, rect, index, tint);
        true
    }

    /// 按序号绘制。`index` 越界时静默不画。
    pub fn paint_index(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        rect: Rect,
        index: usize,
        tint: Color32,
    ) {
        if index >= BPMN_COUNT {
            return;
        }
        let (u0, v0, u1, v1) = bpmn_uv(index);
        let uv = Rect::from_min_max(pos2(u0, v0), pos2(u1, v1));
        let tid = self.texture_id(ctx);
        painter.image(tid, rect, uv, tint);
    }

    /// 取（惰性创建并缓存）某个图标在给定分辨率下的矢量纹理。
    /// 用 resvg 解析原始 SVG（currentColor→白），渲染成白色掩码；FIFO 淘汰超量缓存。
    fn vector_texture(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        px: u32,
    ) -> Option<TextureHandle> {
        let key = (name.to_string(), px);
        if let Some(handle) = self.vector_textures.get(&key) {
            return Some(handle.clone());
        }
        let svg = bpmn_svg_bytes(name)?;
        let handle = rasterize_vector(ctx, svg, px, name)?;

        if self.vector_textures.len() >= VECTOR_CACHE_LIMIT
            && let Some(old) = self.vector_order.first().cloned()
        {
            self.vector_textures.remove(&old);
            self.vector_order.remove(0);
        }
        self.vector_textures.insert(key.clone(), handle.clone());
        self.vector_order.push(key);
        Some(handle)
    }

    /// 把图标按正方形铺进 `rect`（保持长宽比居中），用于图形库小格子与画布节点。
    ///
    /// 小尺寸走编译期图集（零解析）；超过图集单元分辨率时按物理像素走矢量重绘并缓存。
    /// 两条路径都用 `tint` 上色，主题色行为一致。
    pub fn paint_fit(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        rect: Rect,
        name: &str,
        tint: Color32,
    ) -> bool {
        let Some(index) = bpmn_index(name) else {
            return false;
        };
        let side = rect.width().min(rect.height());
        let square = Rect::from_center_size(rect.center(), vec2(side, side));

        let physical_side = side * ctx.pixels_per_point();
        if needs_vector(physical_side) {
            let px = vector_resolution(physical_side);
            if let Some(handle) = self.vector_texture(ctx, name, px) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(handle.id(), square, uv, tint);
                return true;
            }
            // 矢量重绘失败（理论上不会）时回退图集，保证总有可见图标。
        }
        self.paint_index(ctx, painter, square, index, tint);
        true
    }

    /// 已加载纹理的字节数（用于测试 / 诊断）。
    pub fn atlas_bytes() -> usize {
        BPMN_ATLAS_RGBA.len()
    }

    /// 当前矢量缓存的纹理数量（用于测试 FIFO 淘汰）。
    pub fn vector_cache_len(&self) -> usize {
        self.vector_textures.len()
    }
}

/// 用 resvg 把原始 SVG 矢量渲染成白色掩码纹理（大尺寸兜底）。
/// 与 build.rs 的图集渲染口径一致：currentColor→白、按内容最长边铺满画布、
/// 输出预乘 RGBA，配合 egui tint 上色。
fn rasterize_vector(ctx: &egui::Context, svg: &[u8], px: u32, name: &str) -> Option<TextureHandle> {
    let text = std::str::from_utf8(svg).ok()?;
    let white = text.replace("currentColor", "#ffffff");
    let opts = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(white.as_bytes(), &opts).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height()).max(1.0);
    let ts = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, ts, &mut pixmap.as_mut());
    let image =
        egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data());
    Some(ctx.load_texture(
        format!("bpmn-vector:{name}:{px}"),
        image,
        TextureOptions::LINEAR,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_has_all_112_icons() {
        assert_eq!(BPMN_COUNT, 112);
        assert_eq!(BPMN_NAMES.len(), 112);
        // 官方样例名必须在表内。
        for name in [
            "user",
            "lane-insert-above",
            "intermediate-event-catch-non-interrupting-escalation",
        ] {
            assert!(bpmn_index(name).is_some(), "缺少图标 {name}");
        }
        assert!(bpmn_index("no-such-icon").is_none());
    }

    #[test]
    fn atlas_bytes_match_dimensions() {
        assert_eq!(
            BPMN_ATLAS_RGBA.len(),
            BPMN_ATLAS_W as usize * BPMN_ATLAS_H as usize * 4
        );
        // 至少有可见像素，防止 build.rs 渲染空白图集。
        let alpha = BPMN_ATLAS_RGBA.iter().skip(3).step_by(4);
        assert!(alpha.filter(|&&a| a > 0).count() > 10_000);
    }

    #[test]
    fn uv_stays_in_unit_square() {
        for i in 0..BPMN_COUNT {
            let (u0, v0, u1, v1) = bpmn_uv(i);
            assert!((0.0..=1.0).contains(&u0) && (0.0..=1.0).contains(&u1));
            assert!((0.0..=1.0).contains(&v0) && (0.0..=1.0).contains(&v1));
            assert!(u1 > u0 && v1 > v0);
        }
    }

    #[test]
    fn small_sizes_use_atlas_large_sizes_use_vector() {
        // 图集单元 96px：小尺寸走图集，超过阈值才触发矢量。
        assert!(!needs_vector(96.0));
        assert!(!needs_vector(48.0));
        assert!(needs_vector(96.1));
        assert!(needs_vector(300.0));
    }

    #[test]
    fn vector_resolution_quantizes_to_power_of_two() {
        assert_eq!(vector_resolution(50.0), VECTOR_MIN_PX); // 下限
        assert_eq!(vector_resolution(100.0), 128);
        assert_eq!(vector_resolution(130.0), 256);
        assert_eq!(vector_resolution(300.0), 512);
        assert_eq!(vector_resolution(1025.0), 2048);
        assert_eq!(vector_resolution(9999.0), VECTOR_MAX_PX); // 上限
    }

    #[test]
    fn raw_svg_bytes_available_for_all_icons() {
        for name in BPMN_NAMES {
            let svg = bpmn_svg_bytes(name)
                .unwrap_or_else(|| panic!("图标 {name} 缺少原始 SVG 字节（矢量兜底会失效）"));
            assert!(
                std::str::from_utf8(svg).unwrap().contains("<svg"),
                "{name} 的原始字节不是 SVG"
            );
        }
    }

    #[test]
    fn vector_rasterize_produces_visible_mask() {
        // 直接验证 resvg 矢量重绘能产出纹理句柄（egui Context 即可，不需要窗口）。
        let ctx = egui::Context::default();
        let svg = bpmn_svg_bytes("user").unwrap();
        let handle = rasterize_vector(&ctx, svg, 256, "user");
        assert!(handle.is_some(), "矢量重绘应产出纹理");
    }

    #[test]
    fn paint_fit_reuses_cached_vector_texture() {
        let ctx = egui::Context::default();
        let mut atlas = BpmnAtlas::default();
        assert_eq!(atlas.vector_cache_len(), 0);
        // 同一图标同一分辨率两次：第二次命中缓存，数量仍为 1。
        let a = atlas.vector_texture(&ctx, "user", 256).unwrap();
        let b = atlas.vector_texture(&ctx, "user", 256).unwrap();
        assert_eq!(a.id(), b.id());
        assert_eq!(atlas.vector_cache_len(), 1);
        // 不同分辨率生成不同纹理。
        let c = atlas.vector_texture(&ctx, "user", 512).unwrap();
        assert_ne!(a.id(), c.id());
        assert_eq!(atlas.vector_cache_len(), 2);
    }

    #[test]
    fn vector_cache_evicts_fifo_when_full() {
        let ctx = egui::Context::default();
        let mut atlas = BpmnAtlas::default();
        // 塞入超过上限的不同图标×分辨率组合，验证 FIFO 淘汰把数量压在上限内。
        for i in 0..(VECTOR_CACHE_LIMIT + 8) {
            let name = BPMN_NAMES[i % BPMN_COUNT];
            let px = vector_resolution((i as f32 + 1.0) * 37.0);
            let _ = atlas.vector_texture(&ctx, name, px);
        }
        assert!(atlas.vector_cache_len() <= VECTOR_CACHE_LIMIT);
    }
}
