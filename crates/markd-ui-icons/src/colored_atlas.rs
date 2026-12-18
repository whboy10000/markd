//! 彩色图集访问层：aws3(293) + networks(57) 共 350 个原色小图标。
//!
//! 图集由 `build.rs` 编译期预栅格化，运行时只做一次纹理上传；
//! 之后每帧绘制只是「取句柄 + 算 UV + GPU 采样」，没有 SVG 解析、没有 resvg、
//! 没有纹理淘汰重画。侧栏即使每帧画 350 个图标也不会掉帧。
//!
//! data-viz 图表与宽幅甘特图不在图集内：前者需要大尺寸清晰度，后者是宽幅内容，
//! 继续走 `DataVizCache` 的按需矢量路径。

use egui::{Color32, Context, Painter, Rect, TextureHandle, TextureOptions, pos2, vec2};

include!(concat!(env!("OUT_DIR"), "/colored_atlas.rs"));

/// 惰性创建（一次）图集纹理。
pub fn texture(ctx: &Context) -> TextureHandle {
    let image = egui::ColorImage::from_rgba_premultiplied(
        [COLORED_ATLAS_W as usize, COLORED_ATLAS_H as usize],
        COLORED_ATLAS_RGBA,
    );
    ctx.load_texture("colored-atlas", image, TextureOptions::LINEAR)
}

/// 把图集内某个图标画到 `rect`；名称不在图集中时静默返回 false。
/// `slot` 由调用方持有，保证纹理只上传一次。
pub fn paint(
    slot: &mut Option<TextureHandle>,
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    name: &str,
) -> bool {
    let Some(index) = colored_index(name) else {
        return false;
    };
    let handle = slot.get_or_insert_with(|| texture(ctx));
    let (u0, v0, u1, v1) = colored_uv(index);
    // 图集单元内已按内容包围盒居中铺满正方形；运行时按窄边等比显示即可。
    let side = rect.width().min(rect.height());
    let target = Rect::from_center_size(rect.center(), vec2(side, side));
    let uv = Rect::from_min_max(pos2(u0, v0), pos2(u1, v1));
    painter.image(handle.id(), target, uv, Color32::WHITE);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_covers_350_icons_with_valid_uv() {
        assert_eq!(COLORED_COUNT, 350);
        const {
            assert!(COLORED_COLS * COLORED_ROWS >= COLORED_COUNT);
        }
        for i in 0..COLORED_COUNT {
            let (u0, v0, u1, v1) = colored_uv(i);
            assert!(u0 >= 0.0 && v0 >= 0.0 && u1 <= 1.0 && v1 <= 1.0);
            assert!(u1 > u0 && v1 > v0);
        }
    }

    #[test]
    fn atlas_index_lookup() {
        assert!(colored_index("0000_Action").is_some());
        assert!(colored_index("0000_Biometric_Reader").is_some());
        assert!(colored_index("bar").is_none());
        assert!(colored_index("gantt").is_none());
    }

    #[test]
    fn atlas_covers_every_embedded_small_icon() {
        for (name, _, _) in crate::aws3::AWS3 {
            assert!(colored_index(name).is_some(), "aws3 图标未进图集: {name}");
        }
        for (name, _, _) in crate::networks::NETWORKS {
            assert!(
                colored_index(name).is_some(),
                "networks 图标未进图集: {name}"
            );
        }
    }
}
