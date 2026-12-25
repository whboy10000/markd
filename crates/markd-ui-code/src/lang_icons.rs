//! 语言选择器的品牌图标：来自 devicon 的 SVG，编译期随二进制嵌入。
//!
//! - `build.rs` 读取 `assets/lang-icons/mapping.tsv`，把每个语言写法映射到
//!   `include_bytes!` 的 SVG（发布包不携带资源目录，也不在运行时读盘）；
//! - 首次绘制时用 resvg 栅格化成 64px 纹理并缓存到 egui 上下文里；
//! - 没有收录的冷门语言 / 自定义语言统一画一个简洁的 `</>` 代码徽标，不再用
//!   两字母缩写凑数。

use std::collections::HashMap;

use egui::{
    Color32, ColorImage, Context, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions, pos2,
};

mod table {
    include!(concat!(env!("OUT_DIR"), "/lang_icon_table.rs"));
}

const TEX_SIZE: u32 = 64;
const FILL: f32 = 0.88;

#[derive(Clone)]
struct CachedIcon {
    texture: TextureHandle,
    /// 图标整体偏暗：放在深色主题的浅色底块上才看得清。
    needs_light_tile: bool,
}

#[derive(Clone, Default)]
struct IconCache {
    map: HashMap<&'static str, CachedIcon>,
}

/// 绘制语言图标徽标时的配色（由调用方按深浅主题 / 悬停态给出）。
#[derive(Clone, Copy)]
pub struct BadgeStyle {
    /// 普通图标的底块色
    pub tile: Color32,
    /// 偏暗图标在深色主题下的浅色底块
    pub tile_light: Color32,
    /// 底块描边
    pub border: Color32,
    /// 无内置图标时 `</>` 兜底图形的墨色
    pub fallback: Color32,
    pub radius: u8,
}

/// 把围栏语言写法归一成图标表 key（第一个词、小写、去 `.` 前缀）。
fn icon_key(raw: &str) -> String {
    raw.split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_start_matches('.')
        .to_ascii_lowercase()
}

fn resolve_slug(primary: &str, fallback: &str) -> Option<&'static str> {
    let k = icon_key(primary);
    if !k.is_empty()
        && let Some(slug) = table::lang_icon_key_lookup(&k)
    {
        return Some(slug);
    }
    let k = icon_key(fallback);
    if !k.is_empty() {
        return table::lang_icon_key_lookup(&k);
    }
    None
}

/// 给 UI / 测试用：某种语言是否有 devicon 图标（返回 slug）。
pub fn language_icon_slug(primary: &str, fallback: &str) -> Option<&'static str> {
    resolve_slug(primary, fallback)
}

fn cache_id() -> egui::Id {
    egui::Id::unique("markd_lang_icon_tex_cache_v1")
}

fn load_icon(ctx: &Context, slug: &'static str) -> Option<CachedIcon> {
    if let Some(found) = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<IconCache>(cache_id())
            .map
            .get(slug)
            .cloned()
    }) {
        return Some(found);
    }
    let bytes = table::lang_icon_by_slug(slug)?;
    let image = rasterize(bytes, TEX_SIZE)?;
    let needs_light_tile = is_dark_icon(&image);
    let texture = ctx.load_texture(
        format!("markd_lang_icon:{slug}"),
        image,
        TextureOptions::LINEAR,
    );
    let icon = CachedIcon {
        texture,
        needs_light_tile,
    };
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<IconCache>(cache_id())
            .map
            .insert(slug, icon.clone());
    });
    Some(icon)
}

/// 在 `rect` 里画一个圆角底块 + 语言图标；没有图标时画 `</>` 兜底。
///
/// `primary` 优先（支持别名行，如 `k8s` → Kubernetes），`fallback` 一般是规范 id。
pub fn paint_lang_badge(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    primary: &str,
    fallback: &str,
    style: BadgeStyle,
) {
    let icon = resolve_slug(primary, fallback).and_then(|slug| load_icon(ctx, slug));
    let tile = match &icon {
        Some(i) if i.needs_light_tile => style.tile_light,
        _ => style.tile,
    };
    painter.rect_filled(rect, egui::CornerRadius::same(style.radius), tile);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(style.radius),
        Stroke::new(1.0, style.border),
        egui::StrokeKind::Inside,
    );
    if let Some(icon) = icon {
        // 底块 22px、图标本体 16px：四周留 3px 呼吸空间，logo 不会贴死圆角。
        let inset = (rect.width() * 0.15).clamp(2.0, 4.0);
        let icon_rect = rect.shrink(inset);
        painter.image(
            icon.texture.id(),
            icon_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    let pk = icon_key(primary);
    let fk = icon_key(fallback);
    let plain = matches!(pk.as_str(), "" | "plaintext" | "text")
        || pk.is_empty()
        || matches!(fk.as_str(), "plaintext" | "text");
    if plain {
        // 纯文本用柔和的「Aa」标记，比 `</>` 更贴合语义。
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Aa",
            egui::FontId::proportional(rect.width() * 0.40),
            style.fallback,
        );
        return;
    }
    paint_fallback_code_glyph(painter, rect, style.fallback);
}

/// 兜底图形：矢量画一个简洁的 `</>`，比两字母缩写在 22px 下更清晰。
fn paint_fallback_code_glyph(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width() * 0.30;
    let stroke = Stroke::new((rect.width() * 0.085).max(1.25), color);
    let p = |x: f32, y: f32| Pos2::new(c.x + x * s, c.y + y * s);
    painter.add(egui::Shape::line(
        vec![p(-0.72, -0.62), p(-1.18, 0.0), p(-0.72, 0.62)],
        stroke,
    ));
    painter.add(egui::Shape::line(
        vec![p(0.72, -0.62), p(1.18, 0.0), p(0.72, 0.62)],
        stroke,
    ));
    painter.line_segment([p(0.26, 0.78), p(-0.26, -0.78)], stroke);
}

/// 语言下拉行里的标准徽标样式（按深浅主题自适应）。
pub fn row_badge_style(dark: bool, hovered_or_current: bool) -> BadgeStyle {
    if dark {
        BadgeStyle {
            tile: Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                if hovered_or_current { 22 } else { 12 },
            ),
            tile_light: Color32::from_rgb(0xe9, 0xec, 0xf6),
            border: Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                if hovered_or_current { 48 } else { 26 },
            ),
            fallback: Color32::from_rgb(0x9a, 0xa2, 0xff),
            radius: 7,
        }
    } else {
        BadgeStyle {
            tile: if hovered_or_current {
                Color32::WHITE
            } else {
                Color32::from_rgb(0xf5, 0xf6, 0xfb)
            },
            tile_light: Color32::WHITE,
            border: if hovered_or_current {
                Color32::from_rgba_unmultiplied(99, 102, 241, 86)
            } else {
                Color32::from_rgba_unmultiplied(99, 102, 241, 34)
            },
            fallback: Color32::from_rgb(0x63, 0x66, 0xf1),
            radius: 7,
        }
    }
}

/// 语言按钮胶囊里的徽标样式（顶部常驻按钮 / 最近使用 chip）。
pub fn chip_badge_style(dark: bool, active: bool) -> BadgeStyle {
    if dark {
        BadgeStyle {
            tile: Color32::from_rgba_unmultiplied(255, 255, 255, if active { 24 } else { 12 }),
            tile_light: Color32::from_rgb(0xe9, 0xec, 0xf6),
            border: Color32::from_rgba_unmultiplied(255, 255, 255, if active { 54 } else { 26 }),
            fallback: Color32::from_rgb(0x9a, 0xa2, 0xff),
            radius: 6,
        }
    } else {
        BadgeStyle {
            tile: if active {
                Color32::WHITE
            } else {
                Color32::from_rgb(0xf7, 0xf8, 0xfc)
            },
            tile_light: Color32::WHITE,
            border: if active {
                Color32::from_rgba_unmultiplied(99, 102, 241, 96)
            } else {
                Color32::from_rgba_unmultiplied(99, 102, 241, 38)
            },
            fallback: Color32::from_rgb(0x63, 0x66, 0xf1),
            radius: 6,
        }
    }
}

/// 旧的 `language_combo`（egui ComboBox）也用同一套徽标，但不知道 `Theme`，
/// 直接按 `Visuals` 推一套中性配色。
pub fn combo_badge_style(ui: &egui::Ui, selected: bool) -> BadgeStyle {
    let dark = ui.visuals().dark_mode;
    let accent = ui.visuals().selection.stroke.color;
    if dark {
        BadgeStyle {
            tile: Color32::from_rgba_unmultiplied(255, 255, 255, if selected { 26 } else { 16 }),
            tile_light: Color32::from_rgb(0xe9, 0xec, 0xf6),
            border: Color32::from_rgba_unmultiplied(255, 255, 255, 44),
            fallback: accent,
            radius: 5,
        }
    } else {
        BadgeStyle {
            tile: Color32::from_rgb(0xf3, 0xf4, 0xfa),
            tile_light: Color32::WHITE,
            border: Color32::from_rgba_unmultiplied(0, 0, 0, 28),
            fallback: accent,
            radius: 5,
        }
    }
}

fn rasterize(bytes: &[u8], px: u32) -> Option<ColorImage> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let bbox = tree.root().abs_stroke_bounding_box();
    let canvas = tree.size();
    let (bw, bh) = if bbox.width() > 0.5 && bbox.height() > 0.5 {
        (bbox.width(), bbox.height())
    } else {
        (canvas.width(), canvas.height())
    };
    let fit = px as f32 * FILL / bw.max(bh).max(1.0);
    let base = px as f32 / canvas.width().max(canvas.height()).max(1.0);
    // 限制极端放大小图标，避免糊。
    let scale = fit.min(base * 3.0);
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
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale)
        .post_translate(px as f32 / 2.0 - cx * scale, px as f32 / 2.0 - cy * scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied(
        [px as usize, px as usize],
        pixmap.data(),
    ))
}

/// 统计不透明像素的平均亮度，判断图标是否需要浅色底块。
fn is_dark_icon(image: &ColorImage) -> bool {
    let mut sum = 0.0f32;
    let mut n = 0u32;
    for px in &image.pixels {
        if px.a() > 24 {
            let r = px.r() as f32;
            let g = px.g() as f32;
            let b = px.b() as f32;
            sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
            n += 1;
        }
    }
    n > 0 && (sum / n as f32) < 112.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devicon_table_embeds_common_languages() {
        for (key, slug) in [
            ("rust", "rust"),
            ("c++", "cplusplus"),
            ("py", "python"),
            ("ts", "typescript"),
            ("k8s", "kubernetes"),
            ("dockerfile", "docker"),
            ("vue", "vuejs"),
            ("plaintext", ""),
        ] {
            let got = language_icon_slug(key, key).unwrap_or("");
            assert_eq!(got, slug, "语言 {key} 的 devicon 映射不应漂移");
        }
    }

    #[test]
    fn unknown_language_falls_back_without_panicking() {
        assert_eq!(language_icon_slug("MyLang!", "mylang"), None);
        // 别名能命中规范 id 的图标。
        assert_eq!(language_icon_slug("flutter", "dart"), Some("flutter"));
    }

    #[test]
    fn svg_rasters_are_non_empty_and_trimmed() {
        let bytes = table::lang_icon_by_slug("rust").expect("rust icon embedded");
        let img = rasterize(bytes, 64).expect("rust svg rasterizes");
        assert_eq!(img.size, [64, 64]);
        assert!(img.pixels.iter().any(|p| p.a() > 32), "图标不应是空白");
        let opaque: Vec<_> = img.pixels.iter().filter(|p| p.a() > 32).collect();
        assert!(!opaque.is_empty());
    }
}
