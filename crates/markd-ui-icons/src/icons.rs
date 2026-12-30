//! 侧边栏 / 首页目录树文件图标。
//!
//! 图标来自 `assets/file-icons`（VS Code Material Icon Theme 的彩色矢量 SVG，
//! 已收录 900+ 个常用文件、文件夹、编程语言、构建工具与可执行文件类型）。
//! `build.rs` 扫描素材目录生成编译期字节表，运行时用 resvg 栅格化成 egui 纹理
//! 并缓存，发布包不需要额外携带图标目录，也不依赖工作区 assets。
//!
//! 文件名 / 扩展名 / 文件夹名映射由 `scripts/generate_material_icons.py` 从
//! `assets/vscode-material-icon-theme-main` 的官方规则生成到 `material_map.rs`。
//! 新增素材只要把 SVG 放进 `assets/file-icons/`，再重新生成映射表即可。

use egui::{ColorImage, TextureHandle, TextureOptions, Ui};
use std::collections::HashMap;
use std::path::Path;

/// 首次显示时栅格化的尺寸。侧栏图标画 28pt，按 ~3.4x 渲染保证高分屏边缘不发虚。
const PIXELS: u32 = 96;
/// 侧栏图标的逻辑尺寸（pt）。
pub const SIZE: f32 = 28.0;
/// 内容归一化后允许的最大放大倍数。
///
/// 素材库里既有 16 viewBox 的满幅图标，也有 32/24 viewBox 的图标，画布内留白
/// 差异很大（实测可见图形只占画布长边的 75%～94%）。按内容包围盒归一化可以让
/// 所有图标视觉大小一致；但极个别素材的内容只有几个单位（如 16 viewBox 里画了
/// 一个 4 单位的小点），无限放大会变成一坨马赛克，用这个上限兜住。
const MAX_UPSCALE: f32 = 4.0;
/// 内容长边占目标框的比例，剩下的当呼吸空间，避免图标贴死文件名。
const FILL: f32 = 0.94;

#[derive(Default)]
pub struct IconCache {
    textures: HashMap<String, TextureHandle>,
    /// BPMN 图集纹理：编译期预光栅化，惰性上传，所有 BPMN 图标共用一张纹理。
    pub bpmn: crate::bpmn::BpmnAtlas,
    /// 数据可视化图表纹理：编译期嵌入 SVG，按需栅格化并缓存。
    pub dataviz: crate::dataviz::DataVizCache,
}

impl IconCache {
    /// 画一个图标。未知 key 会退回普通文件图标，不会出现空白。
    pub fn show(&mut self, ui: &mut Ui, key: &str, size: f32) -> egui::Response {
        let ctx = ui.ctx().clone();
        if !self.textures.contains_key(key) {
            let resolved = resolve_icon_key(key);
            let bytes = icon_bytes(resolved).unwrap_or_default();
            let image = rasterize(bytes, PIXELS);
            let handle = ctx.load_texture(key, image, TextureOptions::LINEAR);
            self.textures.insert(key.to_string(), handle);
        }
        let texture = self.textures.get(key).expect("刚插入的图标纹理").clone();
        ui.add(
            egui::Image::new(&texture)
                .fit_to_exact_size(egui::vec2(size, size))
                .sense(egui::Sense::hover()),
        )
    }

    /// 画一个 16×16 画布的单色 UI 图标（Codicon 风格），用 `tint` 上色。
    ///
    /// 与文件图标不同：这里不做内容包围盒归一化，保留素材本身的留白和线宽，
    /// 这样 16px 下才是 VS Code 那种标准网格里的线性图标。
    pub fn paint_ui(
        &mut self,
        ui: &Ui,
        rect: egui::Rect,
        key: &str,
        size: f32,
        tint: egui::Color32,
    ) {
        let texture = match self.textures.get(key) {
            Some(t) => t.clone(),
            None => {
                let bytes = ui_icon_bytes(key)
                    .or_else(|| architecture_icon_bytes(key))
                    .unwrap_or_default();
                let image = rasterize_canvas(bytes, PIXELS);
                let handle = ui.ctx().load_texture(key, image, TextureOptions::LINEAR);
                self.textures.insert(key.to_string(), handle.clone());
                handle
            }
        };
        let r = egui::Rect::from_center_size(rect.center(), egui::vec2(size, size));
        egui::Image::new(&texture).tint(tint).paint_at(ui, r);
    }

    /// 按原始配色绘制一个图标（不做单色 tint），用于需要保留品牌色的标签图标。
    pub fn paint_color_icon(&mut self, ui: &Ui, rect: egui::Rect, key: &str) {
        let cache_key = format!("color:{key}");
        let texture = match self.textures.get(&cache_key) {
            Some(t) => t.clone(),
            None => {
                let bytes = ui_icon_bytes(key)
                    .or_else(|| architecture_icon_bytes(key))
                    .unwrap_or_default();
                let image = rasterize(bytes, PIXELS);
                let handle = ui
                    .ctx()
                    .load_texture(&cache_key, image, TextureOptions::LINEAR);
                self.textures.insert(cache_key, handle.clone());
                handle
            }
        };
        egui::Image::new(&texture).paint_at(ui, rect);
    }

    /// 取单色 UI 图标的纹理句柄，供 `egui::Image` 之类的控件内嵌使用
    /// （例如设置导航里「图标 + 文字」的 selectable 按钮）。
    /// 首次使用时栅格化并缓存，与 `paint_ui` 共用同一份纹理。
    pub fn ui_texture(&mut self, ui: &Ui, key: &str) -> TextureHandle {
        if let Some(t) = self.textures.get(key) {
            return t.clone();
        }
        let bytes = ui_icon_bytes(key)
            .or_else(|| architecture_icon_bytes(key))
            .unwrap_or_default();
        let image = rasterize_canvas(bytes, PIXELS);
        let handle = ui.ctx().load_texture(key, image, TextureOptions::LINEAR);
        self.textures.insert(key.to_string(), handle.clone());
        handle
    }
}

/// 找不到精确图标时的兜底：新文件夹若没有独立的展开态素材，就退回同一图标的
/// 闭合态；文件夹仍找不到就用通用文件夹，文件才退回通用文件图标。
fn resolve_icon_key(key: &str) -> &str {
    if icon_bytes(key).is_some() {
        return key;
    }
    if let Some(base) = key.strip_suffix("-open") {
        if icon_bytes(base).is_some() {
            return base;
        }
    }
    if key.starts_with("folder") {
        return "folder";
    }
    "file"
}

/// SVG → egui 图像。resvg 输出预乘 RGBA，正好对应 `from_rgba_premultiplied`。
///
/// 缩放基准是**内容包围盒**而不是画布：素材库里画布尺寸不统一（viewBox 有
/// 16 / 24 / 32 / 64 / 256 …），按画布缩放会把透明边距也一起算进去，导致不同
/// 图标视觉大小差好几档、整体偏小。改成按内容长边铺满目标框后，所有图标看起来
/// 一样大。
fn rasterize(bytes: &[u8], px: u32) -> ColorImage {
    let tree = match resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()) {
        Ok(t) => t,
        Err(_) => {
            return ColorImage::filled([px as usize, px as usize], egui::Color32::TRANSPARENT);
        }
    };
    let mut pixmap = match resvg::tiny_skia::Pixmap::new(px, px) {
        Some(p) => p,
        None => return ColorImage::filled([px as usize, px as usize], egui::Color32::TRANSPARENT),
    };

    // 内容包围盒；退化素材（空路径）退回整块画布，避免除零。
    // 含描边的包围盒：Material 图标常用粗描边，只按几何外框归一化会让描边被画布裁掉。
    let bbox = tree.root().abs_stroke_bounding_box();
    let canvas = tree.size();
    let (bw, bh) = if bbox.width() > 0.5 && bbox.height() > 0.5 {
        (bbox.width(), bbox.height())
    } else {
        (canvas.width(), canvas.height())
    };

    // 内容长边铺满目标框（留一点呼吸空间，不让图标贴死文字）。
    let fit = px as f32 * FILL / bw.max(bh);
    // 极小内容（画布上只有几个单位）需要限制放大倍数，否则 96px 下会糊成一团。
    let base = px as f32 / canvas.width().max(canvas.height()).max(1.0);
    let scale = fit.min(base * MAX_UPSCALE);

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
    ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data())
}

/// 把任意 SVG 字节栅格化为方形图标，按内容包围盒归一化并支持 currentColor 占位符替换后的着色。
pub fn rasterize_svg_bytes(bytes: &[u8], px: u32) -> Option<ColorImage> {
    resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    Some(rasterize(bytes, px))
}

/// 把磁盘上的 SVG 文件按原始纵横比栅格化成预览图（用于「插入图片」弹窗）。
/// 输出最长边不超过 `max_dim`，像素为预乘 RGBA。
pub fn rasterize_svg_file(path: &Path, max_dim: u32) -> Option<ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let (w0, h0) = (size.width(), size.height());
    if w0 <= 0.0 || h0 <= 0.0 {
        return None;
    }
    let scale = max_dim as f32 / w0.max(h0);
    let out_w = ((w0 * scale).round() as u32).max(1);
    let out_h = ((h0 * scale).round() as u32).max(1);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(out_w, out_h)?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied(
        [out_w as usize, out_h as usize],
        pixmap.data(),
    ))
}

/// 直接按 SVG 画布等比渲染，不做内容包围盒归一化。
/// 用于需要保持 Codicon 原始 16×16 网格留白的 UI 图标。
fn rasterize_canvas(bytes: &[u8], px: u32) -> ColorImage {
    // `currentColor` 在 resvg 里按黑色栅格化，之后 tint 无法上色；
    // 统一换成白色，让 IconCache::paint_ui 的 tint 正常工作。
    let svg = String::from_utf8_lossy(bytes).replace("currentColor", "#ffffff");
    let tree = match resvg::usvg::Tree::from_data(svg.as_bytes(), &resvg::usvg::Options::default())
    {
        Ok(t) => t,
        Err(_) => {
            return ColorImage::filled([px as usize, px as usize], egui::Color32::TRANSPARENT);
        }
    };
    let mut pixmap = match resvg::tiny_skia::Pixmap::new(px, px) {
        Some(p) => p,
        None => return ColorImage::filled([px as usize, px as usize], egui::Color32::TRANSPARENT),
    };
    let canvas = tree.size();
    let scale = px as f32 / canvas.width().max(canvas.height()).max(1.0);
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data())
}

/// 文件夹名字 → 图标 key。展开时优先用 `-open` 变体。
pub fn folder_icon(name: &str, expanded: bool) -> String {
    let lower = name.to_ascii_lowercase();
    let base = match lower.as_str() {
        ".git" | ".gitattributes" => "folder-git",
        ".github" | ".gitlab" | ".github-workflows" => "folder-github",
        ".hg" | ".hgignore" => "folder-mercurial",
        "node_modules" => "folder-node",
        "src" | "source" => "folder-src",
        "lib" | "libs" | "library" => "folder-lib",
        "assets" | "asset" | "images" | "img" | "image" => "folder-images",
        "docs" | "doc" | "documentation" => "folder-docs",
        "test" | "tests" | "__tests__" | "spec" | "specs" => "folder-test",
        "config" | "configs" | ".config" | "cfg" => "folder-config",
        "public" | "static" => "folder-public",
        "build" | "dist" | "out" | "output" => "folder-dist",
        "target" => "folder-target",
        "script" | "scripts" | "bin" | "cmd" => "folder-scripts",
        "style" | "styles" | "css" => "folder-css",
        "sass" | "scss" => "folder-sass",
        "less" => "folder-less",
        "component" | "components" => "folder-components",
        "view" | "views" | "page" | "pages" => "folder-views",
        "route" | "routes" | "router" => "folder-routes",
        "api" | "apis" => "folder-api",
        "server" | "backend" => "folder-server",
        "client" | "frontend" => "folder-client",
        "database" | "db" | "data" => "folder-database",
        "migration" | "migrations" => "folder-migrations",
        "docker" | "containers" => "folder-docker",
        "kubernetes" | "k8s" | "helm" => "folder-kubernetes",
        "terraform" | "infra" | "infrastructure" => "folder-terraform",
        "python" | "venv" | ".venv" | "site-packages" => "folder-python",
        "rust" => "folder-rust",
        "go" | "golang" => "folder-go",
        "java" | "jvm" => "folder-java",
        "javascript" | "js" => "folder-javascript",
        "typescript" | "ts" => "folder-typescript",
        "vue" => "folder-vue",
        "svelte" => "folder-svelte",
        "angular" => "folder-angular",
        "next" | "nextjs" => "folder-next",
        "nuxt" | "nuxtjs" => "folder-nuxt",
        "android" => "folder-android",
        "ios" => "folder-ios",
        "macos" | "darwin" => "folder-macos",
        "linux" => "folder-linux",
        "windows" | "win" => "folder-windows",
        "font" | "fonts" => "folder-font",
        "audio" | "sound" | "sounds" => "folder-audio",
        "video" | "videos" => "folder-video",
        "log" | "logs" => "folder-log",
        "backup" | "backups" => "folder-backup",
        "temp" | "tmp" | ".tmp" => "folder-temp",
        "example" | "examples" | "sample" | "samples" => "folder-examples",
        "template" | "templates" => "folder-template",
        "util" | "utils" | "helper" | "helpers" => "folder-utils",
        "hook" | "hooks" => "folder-hook",
        "middleware" => "folder-middleware",
        "store" | "stores" | "state" => "folder-store",
        "coverage" => "folder-coverage",
        "package" | "packages" => "folder-packages",
        "tool" | "tools" => "folder-tools",
        "resource" | "resources" | "res" => "folder-resource",
        "command" | "commands" | "cli" => "folder-command",
        "markdown" | "md" => "folder-markdown",
        "json" => "folder-json",
        "storybook" | "stories" => "folder-storybook",
        "vscode" | ".vscode" => "folder-vscode",
        "theme" | "themes" => "folder-theme",
        "react" => "folder-react-components",
        _ => {
            let trimmed = lower.trim_start_matches('.');
            crate::material_map::folder_name_icon(trimmed)
                .or_else(|| crate::material_map::folder_name_icon(&lower))
                .unwrap_or("folder")
        }
    };
    if expanded {
        let open = format!("{base}-open");
        if icon_bytes(&open).is_some() {
            open
        } else {
            base.to_string()
        }
    } else {
        base.to_string()
    }
}

/// 文件名 → 图标 key。优先走 Material Icon Theme 官方映射：完整文件名 →
/// 复合扩展名（如 `d.ts`、`component.ts`）→ 普通扩展名；未知类型退回通用文件图标。
pub fn file_icon(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();

    // Cargo 工程文件优先用 Rust 图标，官方表里只按 .toml 归到通用 toml。
    match lower.as_str() {
        "cargo.toml" | "cargo.lock" | "rust-toolchain.toml" | "rust-toolchain" => return "rust",
        _ => {}
    }

    if let Some(icon) = crate::material_map::file_name_icon(&lower) {
        return icon;
    }
    let mut rest = lower.as_str();
    while let Some(pos) = rest.find('.') {
        rest = &rest[pos + 1..];
        if rest.is_empty() {
            break;
        }
        if let Some(icon) = crate::material_map::compound_ext_icon(rest) {
            return icon;
        }
    }
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if let Some(icon) = crate::material_map::file_ext_icon(ext) {
        return icon;
    }

    // 少量官方表没有的兜底类型。
    match ext {
        "nfo" => "document",
        "mobi" | "azw3" => "epub",
        "node" | "nodejs" => "nodejs",
        _ => "file",
    }
}

/// 编译期嵌入的 UI 图标（单色 SVG，绘制时 tint 上色）。
fn ui_icon_bytes(key: &str) -> Option<&'static [u8]> {
    macro_rules! icons {
        ($($name:literal => $file:literal),* $(,)?) => {
            match key {
                $($name => Some(include_bytes!(concat!("../../../assets/ui-icons/", $file))),)*
                _ => None,
            }
        };
    }
    icons! {
        "ui:split-horizontal" => "split-horizontal.svg",
        "ui:split-vertical" => "split-vertical.svg",
        "ui:add" => "add.svg",
        "ui:moon" => "moon.svg",
        "ui:sun" => "sun.svg",
        "ui:close" => "close.svg",
        // 设置窗口左侧导航图标。
        "ui:settings-general" => "settings-general.svg",
        "ui:settings-appearance" => "settings-appearance.svg",
        "ui:settings-heading" => "settings-heading.svg",
        "ui:settings-paragraph" => "settings-paragraph.svg",
        "ui:settings-quote" => "settings-quote.svg",
        "ui:settings-list" => "settings-list.svg",
        "ui:settings-shortcuts" => "settings-shortcuts.svg",
        "ui:settings-personalize" => "settings-personalize.svg",
        "ui:settings-editor" => "settings-editor.svg",
        "ui:settings-advanced" => "settings-advanced.svg",
        "ui:settings-table" => "settings-table.svg",
        "ui:settings-files" => "settings-files.svg",
        "ui:settings-images" => "settings-images.svg",
        "ui:settings-markdown" => "settings-markdown.svg",
        "ui:settings-export" => "settings-export.svg",
    }
}

/// 架构图 Ribbon 使用的编译期 SVG 图标。
fn architecture_icon_bytes(key: &str) -> Option<&'static [u8]> {
    macro_rules! icons {
        ($($name:literal => $file:literal),* $(,)?) => {
            match key {
                $($name => Some(include_bytes!(concat!("../../../assets/architecture-icons/", $file))),)*
                _ => None,
            }
        };
    }
    icons! {
        "arch:file-copy-line" => "file-copy-line.svg",
        "arch:settings-3-line" => "settings-3-line.svg",
        "arch:clipboard-line" => "clipboard-line.svg",
        "arch:arrow-go-back-line" => "arrow-go-back-line.svg",
        "arch:arrow-go-forward-line" => "arrow-go-forward-line.svg",
        "arch:arrow-down-s-line" => "arrow-down-s-line.svg",
        "arch:align-left" => "align-left.svg",
        "arch:list-unordered" => "list-unordered.svg",
        "arch:line-height" => "line-height.svg",
        "arch:text-spacing" => "text-spacing.svg",
        "arch:italic" => "italic.svg",
        "arch:brush-2-line" => "brush-2-line.svg",
        "arch:scissors-2-line" => "scissors-2-line.svg",
        "arch:delete-bin-4-line" => "delete-bin-4-line.svg",
        "arch:paint-fill" => "paint-fill.svg",
        "arch:line-color" => "line-color.svg",
        "arch:shadow" => "shadow.svg",
        "arch:brush" => "brush.svg",
        "arch:file-3-line" => "file-3-line.svg",
        "arch:code-s-line" => "code-s-line.svg",
        "arch:line" => "line.svg",
        "arch:stroke-straight" => "stroke-straight.svg",
        "arch:vector-spline" => "vector-spline.svg",
        "arch:stroke-dynamic" => "stroke-dynamic.svg",
        "arch:vector-bezier-circle" => "vector-bezier-circle.svg",
        "arch:text" => "text.svg",
        "arch:infinity-2" => "infinity-2.svg",
        "arch:pointer-2" => "pointer-2.svg",
        "arch:taosuo-line" => "taosuo-line.svg",
        "arch:shape-roundrect" => "shape-roundrect.svg",
        "arch:layout-2-line" => "layout-2-line.svg",
        "arch:layout-grid-2-line" => "layout-grid-2-line.svg",
        "arch:code-s-slash-line" => "code-s-slash-line.svg",
        "arch:tex" => "tex.svg",
        "arch:link-m" => "link-m.svg",
        "arch:image-line" => "image-line.svg",
        "arch:line-chart-line" => "line-chart-line.svg",
        "arch:map-pin" => "map-pin.svg",
        "arch:message-3-line" => "message-3-line.svg",
        // 主界面侧栏「云文件」导航图标。
        "arch:cloud" => "cloud.svg",
        // 主界面顶栏「通知」按钮图标。
        "arch:mail-unread-line" => "mail-unread-line.svg",
        // 底部状态栏「消息通知」铃铛按钮图标。
        "arch:notification-line" => "notification-line.svg",
        // 主界面左侧「打开」按钮图标。
        "arch:folder-4-line" => "folder-4-line.svg",
        // 主界面侧栏「工作空间」导航图标。
        "arch:home-3-line" => "home-3-line.svg",
        // 标题栏右上角的终端按钮。
        "arch:terminal-fill" => "terminal-fill.svg",
        // 开始选项卡的「AI助手」按钮。
        "arch:robot-user" => "robot-user.svg",
        // 标题栏文档标签与首页文件列表的 Markdown 图标（白底紫线）。
        "arch:markdown" => "markdown.svg",
        // 主编辑区右下角的「回到顶部」按钮。
        "arch:upload-fill" => "upload-fill.svg",
        // 开始选项卡的「导航窗格」按钮。
        "arch:menu-fold-2-line" => "menu-fold-2-line.svg",
        // 开始选项卡的「引用」按钮。
        "arch:quote" => "quote.svg",
        // 插入选项卡的「图片」下拉按钮。
        "arch:photo-plus" => "photo-plus.svg",
        // 图表选项卡的 Mermaid 按钮徽标。
        "arch:favicon-bw" => "favicon_bw.svg",
    }
}

// 由 build.rs 扫描 assets/file-icons 生成，新增 SVG 无需手工登记。
include!(concat!(env!("OUT_DIR"), "/file_icons.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    /// 插入页签用的矢量图必须编译期嵌入且是有效 SVG。
    #[test]
    fn insert_ribbon_icons_are_embedded() {
        for key in [
            "arch:layout-2-line",      // 模板
            "arch:layout-grid-2-line", // 表格
            "arch:code-s-slash-line",  // 代码块
            "arch:tex",                // 公式
            "arch:link-m",             // 链接
            "arch:image-line",         // 图片
            "arch:line-chart-line",    // 图表
            "arch:map-pin",            // 地图
            "arch:message-3-line",     // 评论
            "arch:cloud",              // 主界面「云文件」导航
            "arch:mail-unread-line",   // 主界面「通知」按钮
            "arch:notification-line",  // 底部状态栏「消息通知」铃铛
            "arch:folder-4-line",      // 主界面「打开」按钮
            "arch:home-3-line",        // 主界面「工作空间」导航
            "arch:terminal-fill",      // 标题栏右上角的终端按钮
            "arch:robot-user",         // 开始选项卡的「AI助手」按钮
            "arch:markdown",           // 标题栏与首页的 Markdown 白底紫线图标
            "arch:upload-fill",        // 主编辑区右下角的「回到顶部」按钮
            "arch:menu-fold-2-line",   // 开始选项卡的「导航窗格」按钮
            "arch:quote",              // 开始选项卡的「引用」按钮
            "arch:photo-plus",         // 插入选项卡的「图片」下拉按钮
        ] {
            let bytes =
                architecture_icon_bytes(key).unwrap_or_else(|| panic!("{key} 应编译期嵌入"));
            let text = std::str::from_utf8(bytes).expect("SVG 应为 UTF-8");
            assert!(text.contains("<svg"), "{key} 嵌入内容应是 SVG");
            if key == "arch:markdown" {
                assert!(
                    text.contains("#FFFFFF")
                        && text.contains("linearGradient")
                        && text.contains("#473CCF")
                        && text.contains("#E046EF"),
                    "标题栏与首页标签应使用白底与 icon 同款紫渐变线条的 markdown.svg"
                );
            }
            assert!(text.contains("viewBox"), "{key} SVG 应有 viewBox");
        }
        assert!(architecture_icon_bytes("arch:not-exist").is_none());
    }

    /// Mermaid 按钮徽标：编译期嵌入的 SVG 应有效且能被栅格化成非空蒙版。
    #[test]
    fn mermaid_favicon_is_embedded_svg() {
        let bytes = architecture_icon_bytes("arch:favicon-bw").expect("Mermaid 徽标应编译期嵌入");
        let text = std::str::from_utf8(bytes).expect("徽标 SVG 应为 UTF-8");
        assert!(text.contains("<svg"), "嵌入内容应是 SVG");
        assert!(text.contains("currentColor"), "描边应跟随按钮前景色");
        let image = rasterize_canvas(bytes, 96);
        assert!(
            image.pixels.iter().filter(|p| p.a() > 0).count() > 100,
            "蒙版里应有可见图形"
        );
    }

    /// 设置导航的 9 个图标都要真的嵌入且能栅格化出可见内容，
    /// 防止文件名写错时运行时变空白图标。
    #[test]
    fn settings_nav_icons_are_embedded_and_visible() {
        let keys = [
            "ui:settings-general",
            "ui:settings-appearance",
            "ui:settings-heading",
            "ui:settings-paragraph",
            "ui:settings-quote",
            "ui:settings-list",
            "ui:settings-shortcuts",
            "ui:settings-personalize",
            "ui:settings-editor",
            "ui:settings-advanced",
            "ui:settings-table",
            "ui:settings-files",
            "ui:settings-images",
            "ui:settings-markdown",
            "ui:settings-export",
        ];
        for key in keys {
            let bytes = ui_icon_bytes(key)
                .unwrap_or_else(|| panic!("设置图标 {key} 没嵌入，检查 assets/ui-icons/ 文件名"));
            let image = rasterize_canvas(bytes, PIXELS);
            let opaque = image.pixels.iter().filter(|p| p.a() > 0).count();
            assert!(opaque > 100, "{key} 栅格化后几乎没有像素：{opaque}");
        }
    }

    /// 文件夹按名字、文件按后缀/特殊文件名映射到不同图标。
    #[test]
    fn maps_folders_and_files() {
        assert_eq!(folder_icon("src", false), "folder-src");
        assert_eq!(folder_icon("SRC", true), "folder-src-open");
        assert_eq!(folder_icon("node_modules", true), "folder-node-open");
        assert_eq!(folder_icon(".git", false), "folder-git");
        assert_eq!(folder_icon("不认识的目录", false), "folder");

        assert_eq!(file_icon("README.md"), "readme");
        assert_eq!(file_icon("Cargo.toml"), "rust");
        assert_eq!(file_icon("Dockerfile"), "docker");
        assert_eq!(file_icon("main.rs"), "rust");
        assert_eq!(file_icon("App.vue"), "vue");
        assert_eq!(file_icon("photo.PNG"), "image");
        assert_eq!(file_icon("unknown.xyz"), "file");
    }

    /// 映射表里出现的每个 key 都必须真的嵌入了对应 SVG，防止改名字后运行时变空白。
    #[test]
    fn every_mapped_icon_is_embedded() {
        for name in [
            "src",
            "lib",
            "node_modules",
            ".git",
            ".github",
            "assets",
            "docs",
            "tests",
            "config",
            "public",
            "dist",
            "target",
            "scripts",
            "styles",
            "sass",
            "components",
            "pages",
            "routes",
            "api",
            "server",
            "client",
            "database",
            "migrations",
            "docker",
            "k8s",
            "terraform",
            "python",
            "rust",
            "go",
            "java",
            "js",
            "ts",
            "vue",
            "svelte",
            "angular",
            "next",
            "nuxt",
            "android",
            "ios",
            "macos",
            "linux",
            "windows",
            "fonts",
            "audio",
            "video",
            "logs",
            "backup",
            "tmp",
            "examples",
            "templates",
            "utils",
            "hooks",
            "middleware",
            "store",
            "coverage",
            "packages",
            "tools",
            "resources",
            "cli",
            "markdown",
            "json",
            "storybook",
            ".vscode",
            "themes",
            "react",
            ".hg",
            "unmapped",
        ] {
            let closed = folder_icon(name, false);
            let opened = folder_icon(name, true);
            assert!(
                icon_bytes(&closed).is_some(),
                "缺少图标: {name} -> {closed}"
            );
            assert!(
                icon_bytes(&opened).is_some(),
                "缺少展开图标: {name} -> {opened}"
            );
        }

        for name in [
            "README.md",
            "LICENSE",
            "CHANGELOG.md",
            "Makefile",
            "CMakeLists.txt",
            "Dockerfile",
            ".gitignore",
            ".editorconfig",
            ".eslintrc.json",
            "Cargo.toml",
            "package.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "go.mod",
            "pyproject.toml",
            "Gemfile",
            "composer.json",
            "pom.xml",
            "build.gradle",
            "pubspec.yaml",
            "mix.exs",
            "vite.config.ts",
            "next.config.js",
            "nuxt.config.ts",
            "tailwind.config.js",
            "tsconfig.json",
            ".env",
            "a.md",
            "a.txt",
            "a.pdf",
            "a.png",
            "a.svg",
            "a.mp3",
            "a.mp4",
            "a.zip",
            "a.woff2",
            "a.html",
            "a.css",
            "a.scss",
            "a.less",
            "a.js",
            "a.jsx",
            "a.ts",
            "a.tsx",
            "a.vue",
            "a.json",
            "a.yaml",
            "a.toml",
            "a.ini",
            "a.xml",
            "a.csv",
            "a.sql",
            "a.py",
            "a.ipynb",
            "a.rs",
            "a.go",
            "a.java",
            "a.jar",
            "a.kt",
            "a.swift",
            "a.c",
            "a.cpp",
            "a.cs",
            "a.php",
            "a.rb",
            "a.sh",
            "a.ps1",
            "a.lua",
            "a.r",
            "a.dart",
            "a.scala",
            "a.ex",
            "a.erl",
            "a.hs",
            "a.clj",
            "a.ml",
            "a.pl",
            "a.proto",
            "a.graphql",
            "a.tf",
            "a.mmd",
            "a.wasm",
            "a.unknown",
        ] {
            let key = file_icon(name);
            assert!(icon_bytes(key).is_some(), "缺少图标: {name} -> {key}");
        }
    }

    /// 常用开发文件、特殊文件、可执行文件以及常见文件夹都要命中各自图标，
    /// 而且不能因为缺少展开态素材而退化成通用文件图标。
    #[test]
    fn material_mappings_cover_common_dev_and_special_files() {
        for (name, want) in [
            ("Main.java", "java"),
            ("Main.class", "javaclass"),
            ("app.jar", "jar"),
            ("pom.xml", "maven"),
            ("build.gradle", "gradle"),
            ("app.exe", "exe"),
            ("lib.dll", "dll"),
            ("installer.dmg", "disc"),
            ("app.apk", "android"),
            ("script.sh", "console"),
            ("app.ts", "typescript"),
            ("index.d.ts", "typescript-def"),
            ("foo.test.ts", "test-ts"),
            ("Dockerfile", "docker"),
            ("CMakeLists.txt", "cmake"),
            ("package.json", "nodejs"),
            ("Cargo.toml", "rust"),
            ("a.unknownext", "file"),
        ] {
            let key = file_icon(name);
            assert_eq!(key, want, "{name} 的图标映射变了");
            assert!(icon_bytes(key).is_some(), "缺少图标: {name} -> {key}");
        }
        for (name, want) in [
            (".git", "folder-git"),
            ("java", "folder-java"),
            ("node_modules", "folder-node"),
            ("resources", "folder-resource"),
            ("downloads", "folder-download"),
            ("mystery", "folder"),
        ] {
            let closed = folder_icon(name, false);
            let opened = folder_icon(name, true);
            assert_eq!(closed, want, "{name} 的文件夹图标映射变了");
            assert!(
                icon_bytes(&closed).is_some(),
                "缺少图标: {name} -> {closed}"
            );
            assert!(
                icon_bytes(&opened).is_some(),
                "缺少展开图标: {name} -> {opened}"
            );
            assert!(
                opened.starts_with(&want),
                "展开态不应退化成别的图标: {name} -> {opened}"
            );
        }
    }

    /// resvg 必须真的把 SVG 渲染出像素，而不是返回一张全透明图。
    #[test]
    fn rasterizes_svg_to_pixels() {
        let bytes = icon_bytes("folder-mercurial-open").expect("参考图标应存在");
        let image = rasterize(bytes, 32);
        assert_eq!(image.size, [32, 32]);
        assert!(
            image.pixels.iter().any(|p| p.a() > 0),
            "SVG 渲染结果不应是全透明"
        );
    }

    /// 可见像素的包围盒（列/行范围），用于校验归一化效果。
    fn alpha_bbox(image: &ColorImage) -> Option<(usize, usize, usize, usize)> {
        let [w, h] = image.size;
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                if image.pixels[y * w + x].a() > 8 {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
        }
        if x0 > x1 {
            None
        } else {
            Some((x0, y0, x1, y1))
        }
    }

    /// 归一化：不管素材画布是 16 / 24 / 32 / 256 / 960 还是留白多少，
    /// 渲染后可见图形的长边都应铺满目标框的 ~94%，视觉大小才一致。
    #[test]
    fn normalizes_content_across_canvas_sizes() {
        // 画布与留白差异极大的代表：满幅文件夹、竖高文件、扁宽 markdown、
        // 32 画布的 zip、256 画布的 clojure、960 画布负 y 偏移的 json。
        let keys = [
            "folder",
            "file",
            "markdown",
            "zip",
            "clojure",
            "json",
            "folder-src",
            "css",
        ];
        let px = PIXELS;
        for key in keys {
            let bytes = icon_bytes(key).unwrap_or_else(|| panic!("应嵌入图标: {key}"));
            let image = rasterize(bytes, px);
            let (x0, y0, x1, y1) = alpha_bbox(&image).unwrap_or_else(|| panic!("{key} 全透明"));
            let long = (x1 - x0 + 1).max(y1 - y0 + 1) as f32 / px as f32;
            assert!(
                (0.80..=0.999).contains(&long),
                "{key} 长边占框 {long:.2}，未归一化到位（期望 ~{FILL}）"
            );
            // 贴死最外圈像素说明内容被 pixmap 边界裁掉了。
            assert!(
                x0 > 0 && y0 > 0 && x1 + 1 < px as usize && y1 + 1 < px as usize,
                "{key} 内容触到画布边缘，疑似被裁切: bbox={x0},{y0}..{x1},{y1}"
            );
        }
    }

    /// 内容包围盒退化（无绘制内容）时必须走兜底，不能 panic 或除零。
    #[test]
    fn empty_svg_does_not_panic() {
        let bytes = b"<svg viewBox=\"0 0 16 16\" xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        let image = rasterize(bytes, 32);
        assert_eq!(image.size, [32, 32]);
        assert!(image.pixels.iter().all(|p| p.a() == 0));
    }

    /// 全量回归：素材目录里每个 SVG 都必须已嵌入，且归一化后可见图形长边
    /// 铺满图标框的绝大部分；任何素材被裁到画布边缘都算失败。
    #[test]
    fn every_asset_is_embedded_and_normalized() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/file-icons");
        let mut count = 0usize;
        let mut worst = (1.0f32, String::from("-"));
        for entry in std::fs::read_dir(&dir).expect("图标素材目录应存在") {
            let path = entry.expect("目录项可读").path();
            if path.extension().and_then(|s| s.to_str()) != Some("svg") {
                continue;
            }
            let key = path.file_stem().unwrap().to_str().unwrap().to_string();
            let bytes = icon_bytes(&key).unwrap_or_else(|| panic!("素材未嵌入二进制: {key}"));
            let image = rasterize(bytes, PIXELS);
            let (x0, y0, x1, y1) =
                alpha_bbox(&image).unwrap_or_else(|| panic!("渲染全透明: {key}"));
            assert!(
                x0 > 0 && y0 > 0 && x1 + 1 < PIXELS as usize && y1 + 1 < PIXELS as usize,
                "{key} 内容贴边，疑似被裁切: bbox={x0},{y0}..{x1},{y1}"
            );
            let long = (x1 - x0 + 1).max(y1 - y0 + 1) as f32 / PIXELS as f32;
            if long < worst.0 {
                worst = (long, key.clone());
            }
            count += 1;
        }
        println!(
            "共 {count} 个素材全部嵌入；归一化后最小长边占比 {:.3}（素材 {}），阈值 {}",
            worst.0, worst.1, FILL
        );
        assert!(count > 200, "素材数量异常: {count}");
        assert!(worst.0 > 0.5, "存在归一化后仍然过小的素材: {worst:?}");
    }
}
