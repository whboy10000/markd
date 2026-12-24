//! 图片纹理缓存与图片预览绘制。
//!
//! 本地图片直接从磁盘解码；`http(s)` 图片在后台线程下载后缓存成纹理，
//! 这样文档里写图床 URL 时无需本地文件也能直接阅读。

use super::*;
use crate::video::{VideoInfo, VideoSource};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

/// 后台下载完成的远程图片：URL + 解码后的像素（None 表示失败）。
type RemoteImage = (String, Option<egui::ColorImage>);

/// 后台线程解码完成的本地图片：路径 + 缓存代次 + 原始尺寸 + 解码像素。
type LocalImage = (
    PathBuf,
    u64,
    Option<(u32, u32)>,
    Option<egui::ColorImage>,
);

/// 本地图片的异步加载状态：已就绪 / 还没开始或正在解码 / 找不到或解码失败。
pub enum ImageLoad {
    Ready(egui::TextureHandle),
    Loading,
    Failed,
}

/// RaTeX 栅格化得到的公式 PNG 及其尺寸信息（旧路径，仅保留用于缓存测试）。
#[derive(Clone)]
struct PngRenderedMath {
    png: Vec<u8>,
    size: egui::Vec2,
    baseline: f32,
}

/// 一张已经上传到 GPU 的公式图片。
#[derive(Clone)]
pub struct MathImage {
    pub texture: egui::TextureHandle,
    /// 逻辑尺寸（已经除以 device_pixel_ratio）。
    pub size: egui::Vec2,
    /// 基线到图片顶部的逻辑距离，用于行内公式与文字基线对齐。
    pub baseline: f32,
}

const MATH_FONT_SIZE: f32 = 22.0;
const MATH_PADDING: f32 = 4.0;
const MATH_DPR: f32 = 2.0;

/// 用 RaTeX 把 LaTeX 排版并栅格化成透明底 PNG。
/// 黑色字形 + 透明背景，绘制时再按主题 tint，这样浅色/深色可以共用同一份缓存。
fn render_math_png(tex: &str) -> Option<PngRenderedMath> {
    let ast = ratex_parser::parse(tex).ok()?;
    let layout_options = ratex_layout::LayoutOptions {
        color: ratex_types::color::Color::BLACK,
        ..Default::default()
    };
    let layout = ratex_layout::layout(&ast, &layout_options);
    let display_list = ratex_layout::to_display_list(&layout);
    let png = ratex_render::render_to_png(
        &display_list,
        &ratex_render::RenderOptions {
            font_size: MATH_FONT_SIZE,
            padding: MATH_PADDING,
            background_color: ratex_types::color::Color::new(0.0, 0.0, 0.0, 0.0),
            font_dir: String::new(),
            device_pixel_ratio: MATH_DPR,
        },
    )
    .ok()?;

    // RaTeX 的 height 是基线以上高度，depth 是基线以下深度。
    let width_px = (layout.width as f32 * MATH_FONT_SIZE + MATH_PADDING * 2.0) * MATH_DPR;
    let height_px =
        ((layout.height + layout.depth) as f32 * MATH_FONT_SIZE + MATH_PADDING * 2.0) * MATH_DPR;
    let baseline_px = (layout.height as f32 * MATH_FONT_SIZE + MATH_PADDING) * MATH_DPR;
    Some(PngRenderedMath {
        png,
        size: egui::vec2(width_px / MATH_DPR, height_px / MATH_DPR),
        baseline: baseline_px / MATH_DPR,
    })
}

#[cfg(test)]
mod math_tests {
    /// RaTeX + 内嵌字体必须真的产出一张可解码的 PNG。
    #[test]
    fn ratex_renders_png() {
        let math = super::render_math_png("\\frac{a}{b} = c").expect("RaTeX 渲染失败");
        assert!(math.png.starts_with(b"\x89PNG"), "输出不是 PNG");
        let img = image::load_from_memory(&math.png).expect("PNG 解码失败");
        assert!(img.width() > 0 && img.height() > 0);
        assert!(math.size.x > 0.0 && math.size.y > 0.0);
        assert!(math.baseline > 0.0 && math.baseline < math.size.y);
    }

    /// 块级公式提取出的字符串带首尾换行，RaTeX 也必须能渲染。
    #[test]
    fn ratex_accepts_multiline_formula() {
        assert!(
            super::render_math_png("\nE = mc^2\n").is_some(),
            "块级公式渲染失败"
        );
    }

    /// 同一个公式第二次取纹理必须命中缓存，而不是重新渲染。
    #[test]
    fn math_texture_is_cached_by_formula() {
        let ctx = egui::Context::default();
        let mut cache = super::ImageCache::new();
        let first = cache.math_texture(&ctx, "x^2 + y^2").expect("首次渲染失败");
        let second = cache.math_texture(&ctx, "x^2 + y^2").expect("缓存未命中");
        assert_eq!(
            first.texture.id(),
            second.texture.id(),
            "同一公式不应生成第二张纹理"
        );
    }
}

/// 外部图片链接的健康状态：app 层后台检测后每帧发布到 egui 数据里，渲染层据此画失效标记。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageLinkHealth {
    /// 正在检测中。
    Checking,
    /// 链接正常。
    Ok,
    /// 链接失效（如 HTTP 404、无法连接），值为简短原因。
    Failed(String),
}

fn image_link_health_id() -> egui::Id {
    egui::Id::unique("markd_image_link_health_map")
}

/// 发布当前文档的图片链接健康表（App 每帧渲染前调用一次）。
pub fn set_image_link_health(ctx: &egui::Context, map: HashMap<String, ImageLinkHealth>) {
    ctx.data_mut(|d| {
        d.insert_temp(image_link_health_id(), Arc::new(map));
    });
}

/// 读取某个图片链接的健康状态；没有记录时返回 None。
pub fn image_link_health(ctx: &egui::Context, url: &str) -> Option<ImageLinkHealth> {
    ctx.data(|d| {
        d.get_temp::<Arc<HashMap<String, ImageLinkHealth>>>(image_link_health_id())
            .and_then(|m| m.get(url).cloned())
    })
}

pub struct ImageCache {
    local: HashMap<PathBuf, Option<egui::TextureHandle>>,
    remote: HashMap<String, Option<egui::TextureHandle>>,
    /// `math` 代码块按 LaTeX 源字符串缓存纹理；None 表示渲染失败，避免每帧重试。
    math: HashMap<String, Option<MathImage>>,
    /// 原生显示列表公式缓存：key = (公式, 字号×100取整, 显示模式)。
    /// 避免每帧重新解析 RaTeX 与细分字形轮廓。
    math_native: HashMap<(String, u32, MathDisplay), Option<RenderedMath>>,
    /// 正在下载的 URL，避免同一张图重复起线程。
    pending: HashSet<String>,
    rx: Receiver<RemoteImage>,
    tx: Sender<RemoteImage>,
    /// B 站视频元数据缓存：键为视频标识，None 表示已失败（不再重试，避免每帧发请求）。
    videos: HashMap<String, Option<VideoInfo>>,
    /// 正在取元数据的视频标识。
    video_pending: HashSet<String>,
    vrx: Receiver<(String, Option<VideoInfo>)>,
    vtx: Sender<(String, Option<VideoInfo>)>,
    /// 正在后台下载的附件地址：卡片据此把按钮显示成「下载中…」，避免重复点。
    downloading: HashSet<String>,
    /// 正在后台线程解码的本地图片路径。
    local_loading: HashSet<PathBuf>,
    /// 本地图片缓存代次：invalidate 后递增，用来丢弃迟到的旧解码结果。
    local_epoch: HashMap<PathBuf, u64>,
    /// 已知的本地图片原始尺寸（只读文件头，用于骨架占位框按比例占高）。
    local_dims: HashMap<PathBuf, (u32, u32)>,
    lrx: Receiver<LocalImage>,
    ltx: Sender<LocalImage>,
    /// Base64 内联图片（data:image/...）解码缓存；None 表示解码失败。
    data: HashMap<String, Option<egui::TextureHandle>>,
    data_pending: HashSet<String>,
    drx: Receiver<RemoteImage>,
    dtx: Sender<RemoteImage>,
}

impl ImageCache {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let (vtx, vrx) = std::sync::mpsc::channel();
        let (ltx, lrx) = std::sync::mpsc::channel();
        let (dtx, drx) = std::sync::mpsc::channel();
        Self {
            local: HashMap::new(),
            remote: HashMap::new(),
            math: HashMap::new(),
            math_native: HashMap::new(),
            pending: HashSet::new(),
            rx,
            tx,
            videos: HashMap::new(),
            video_pending: HashSet::new(),
            vrx,
            vtx,
            downloading: HashSet::new(),
            local_loading: HashSet::new(),
            local_epoch: HashMap::new(),
            local_dims: HashMap::new(),
            lrx,
            ltx,
            data: HashMap::new(),
            data_pending: HashSet::new(),
            drx,
            dtx,
        }
    }

    /// 本地文件被后台优化/替换后，丢掉该路径的旧纹理，让下一帧重新解码。
    /// 递增代次让仍在后台跑的旧解码结果到货时被丢弃，避免旧图覆盖新图。
    pub fn invalidate_local(&mut self, path: &std::path::Path) {
        self.local.remove(path);
        self.local_dims.remove(path);
        self.local_loading.remove(path);
        let e = self.local_epoch.entry(path.to_path_buf()).or_insert(0);
        *e = e.wrapping_add(1);
    }

    /// 取走后台线程已经解码完的本地图片并上传成纹理。
    fn poll_local(&mut self, ctx: &egui::Context) {
        while let Ok((path, epoch, dims, image)) = self.lrx.try_recv() {
            let cur = self.local_epoch.get(&path).copied().unwrap_or(0);
            if cur != epoch {
                continue;
            }
            self.local_loading.remove(&path);
            if let Some(d) = dims {
                self.local_dims.insert(path.clone(), d);
            }
            let tex = image.map(|ci| {
                ctx.load_texture(
                    format!("markd-local:{}", path.to_string_lossy()),
                    ci,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.local.insert(path, tex);
        }
    }

    /// 懒加载入口：纹理已缓存直接返回；允许加载时起后台线程解码；否则只返回 Loading，
    /// 由渲染层画轻量骨架占位框，等滚动到视口附近再真正解码。
    pub fn local_async(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        allow_load: bool,
    ) -> ImageLoad {
        self.poll_local(ctx);
        if let Some(v) = self.local.get(path) {
            return match v {
                Some(t) => ImageLoad::Ready(t.clone()),
                None => ImageLoad::Failed,
            };
        }
        if !path.is_file() {
            return ImageLoad::Failed;
        }
        if !allow_load {
            return ImageLoad::Loading;
        }
        if !self.local_loading.contains(path) {
            // 即将解码时先只读文件头拿原始尺寸：骨架占位框就能按真实宽高比占高，
            // 避免大图解码完成那一刻整篇内容上下跳动。
            if !self.local_dims.contains_key(path)
                && let Ok(d) = image::image_dimensions(path)
            {
                self.local_dims.insert(path.to_path_buf(), d);
            }
            let epoch = self.local_epoch.get(path).copied().unwrap_or(0);
            self.local_loading.insert(path.to_path_buf());
            let tx = self.ltx.clone();
            let ctx = ctx.clone();
            let p = path.to_path_buf();
            std::thread::spawn(move || {
                // 只读文件头拿尺寸（骨架按比例占高），再整图解码成 RGBA。
                let dims = image::image_dimensions(&p).ok();
                let image = image::open(&p).ok().and_then(|im| {
                    let rgba = im.to_rgba8();
                    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                    if w == 0 || h == 0 {
                        return None;
                    }
                    Some(egui::ColorImage::from_rgba_unmultiplied(
                        [w, h],
                        rgba.as_raw(),
                    ))
                });
                let _ = tx.send((p, epoch, dims, image));
                ctx.request_repaint();
            });
        }
        ImageLoad::Loading
    }

    /// 回收后台解码完成的 Base64 内联图片。
    fn poll_data_uri(&mut self, ctx: &egui::Context) {
        while let Ok((url, img)) = self.drx.try_recv() {
            self.data_pending.remove(&url);
            let tex = img.map(|ci| {
                ctx.load_texture(
                    format!("markd-data:{}", data_uri_cache_key(&url)),
                    ci,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.data.insert(url, tex);
        }
    }

    /// Base64 内联图片的懒加载入口：语义同 [`Self::local_async`]，
    /// 只是从 `data:image/...` 解码而不是读磁盘。
    pub fn data_uri_async(
        &mut self,
        ctx: &egui::Context,
        url: &str,
        allow_load: bool,
    ) -> ImageLoad {
        self.poll_data_uri(ctx);
        if let Some(v) = self.data.get(url) {
            return match v {
                Some(t) => ImageLoad::Ready(t.clone()),
                None => ImageLoad::Failed,
            };
        }
        if !allow_load {
            return ImageLoad::Loading;
        }
        if !self.data_pending.contains(url) {
            self.data_pending.insert(url.to_string());
            let tx = self.dtx.clone();
            let ctx2 = ctx.clone();
            let uri = url.to_string();
            std::thread::spawn(move || {
                let image = crate::data_uri::decode_data_uri(&uri)
                    .and_then(|dec| image::load_from_memory(&dec.bytes).ok())
                    .map(|im| {
                        let rgba = im.to_rgba8();
                        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                        egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw())
                    })
                    .filter(|ci| ci.size[0] > 0 && ci.size[1] > 0);
                let _ = tx.send((uri, image));
                ctx2.request_repaint();
            });
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        ImageLoad::Loading
    }

    /// 已缓存的本地图片原始尺寸（骨架占位框按比例算高）。
    pub fn local_dims(&self, path: &Path) -> Option<(u32, u32)> {
        self.local_dims.get(path).copied()
    }

    pub fn texture(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        if let Some(v) = self.local.get(path) {
            return v.clone();
        }
        // 文件还没写完（例如剪贴板图片正在后台异步落盘）时不要缓存失败结果，
        // 否则后台把 PNG 写进 images/ 后也永远不会重新解码显示。
        if !path.is_file() {
            return None;
        }
        let tex = (|| {
            let img = image::open(path).ok()?.to_rgba8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            if w == 0 || h == 0 {
                return None;
            }
            let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw());
            Some(ctx.load_texture(
                path.to_string_lossy().into_owned(),
                ci,
                egui::TextureOptions::LINEAR,
            ))
        })();
        self.local.insert(path.to_path_buf(), tex.clone());
        tex
    }

    /// 数学代码块纹理：RaTeX 把 LaTeX 排成 PNG，再上传成 egui 纹理。
    /// 以公式源字符串为 key，同一公式只渲染一次。
    pub fn math_texture(&mut self, ctx: &egui::Context, tex: &str) -> Option<MathImage> {
        if let Some(v) = self.math.get(tex) {
            return v.clone();
        }
        let image = render_math_png(tex).and_then(|rendered| {
            let img = image::load_from_memory(&rendered.png).ok()?.to_rgba8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            if w == 0 || h == 0 {
                return None;
            }
            let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw());
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            use std::hash::{Hash, Hasher};
            tex.hash(&mut hasher);
            Some(MathImage {
                texture: ctx.load_texture(
                    format!("markd-math:{:x}", hasher.finish()),
                    ci,
                    egui::TextureOptions::LINEAR,
                ),
                size: rendered.size,
                baseline: rendered.baseline,
            })
        });
        // 新纹理在本帧末尾才上传；请求下一帧，避免公式首帧空白。
        if image.is_some() {
            ctx.request_repaint();
        }
        self.math.insert(tex.to_string(), image.clone());
        image
    }

    /// 原生显示列表公式：直接把 RaTeX 显示列表转成 epaint 形状，不走 PNG。
    /// 按 (公式, 字号, 显示模式) 缓存，解析与字形细分只做一次。
    pub fn math_shapes(
        &mut self,
        tex: &str,
        font_size: f32,
        display: MathDisplay,
    ) -> Option<RenderedMath> {
        let key = (tex.to_string(), (font_size * 100.0).round() as u32, display);
        if let Some(v) = self.math_native.get(&key) {
            return v.clone();
        }
        let rendered = markd_ui_shared::math::render_formula(tex, font_size, display);
        self.math_native.insert(key, rendered.clone());
        rendered
    }

    /// 远程图片纹理：命中缓存直接返回；未命中时启动后台下载（每张图只下一次）。
    pub fn remote_texture(
        &mut self,
        ctx: &egui::Context,
        url: &str,
    ) -> Option<egui::TextureHandle> {
        while let Ok((u, img)) = self.rx.try_recv() {
            self.pending.remove(&u);
            let tex = img.map(|ci| {
                ctx.load_texture(
                    format!("markd-remote:{u}"),
                    ci,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.remote.insert(u, tex);
        }
        if let Some(t) = self.remote.get(url) {
            return t.clone();
        }
        // 已失败过（缓存了 None）就不再自动重试，避免每帧重新发请求。
        if !self.remote.contains_key(url) && !self.pending.contains(url) {
            self.pending.insert(url.to_string());
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let url = url.to_string();
            std::thread::spawn(move || {
                let img = crate::image_host::fetch_remote_image(&url);
                let _ = tx.send((url, img));
                ctx.request_repaint();
            });
        } else if self.pending.contains(url) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        None
    }

    /// 该远程图片是否仍在下载中（用于显示「正在加载」占位框）。
    pub fn remote_loading(&self, url: &str) -> bool {
        self.pending.contains(url)
    }

    /// 该远程图片是否已经缓存过且下载/解码失败。
    pub fn remote_failed(&self, url: &str) -> bool {
        matches!(self.remote.get(url), Some(None))
    }

    /// 只读取缓存（不触发下载）：None 表示还没缓存过，Some(None) 表示失败。
    pub fn remote_cached(&self, url: &str) -> Option<Option<egui::TextureHandle>> {
        self.remote.get(url).cloned()
    }

    /// B 站视频元数据（标题/封面/时长）：命中缓存直接返回；
    /// 未命中时起后台线程调接口——渲染每帧都跑，网络请求只做一次。
    pub fn video_info(&mut self, ctx: &egui::Context, src: &VideoSource) -> Option<&VideoInfo> {
        while let Ok((id, info)) = self.vrx.try_recv() {
            self.video_pending.remove(&id);
            self.videos.insert(id, info);
        }
        let key = src.id();
        if let Some(v) = self.videos.get(&key) {
            return v.as_ref();
        }
        if !self.video_pending.contains(&key) {
            self.video_pending.insert(key.clone());
            let tx = self.vtx.clone();
            let ctx = ctx.clone();
            let src = src.clone();
            std::thread::spawn(move || {
                let info = crate::video::fetch_video_info(&src);
                let _ = tx.send((src.id(), info));
                ctx.request_repaint();
            });
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        None
    }

    /// 该视频是否仍在取元数据（卡片据此显示「正在获取…」而不是「取不到」）。
    pub fn video_loading(&self, src: &VideoSource) -> bool {
        self.video_pending.contains(&src.id())
    }

    /// 标记某附件正在下载（app 层起线程时调用）。
    pub fn begin_download(&mut self, url: &str) {
        self.downloading.insert(url.trim().to_string());
    }

    /// 下载结束，无论成败都要摘掉标记，否则卡片会一直停在「下载中…」。
    pub fn end_download(&mut self, url: &str) {
        self.downloading.remove(url.trim());
    }

    /// 该附件是否正在后台下载。
    pub fn is_downloading(&self, url: &str) -> bool {
        self.downloading.contains(url.trim())
    }

    /// 测试专用：预置元数据，免得单测真去访问 B 站接口。
    #[cfg(test)]
    pub fn prime_video(&mut self, src: &VideoSource, info: Option<VideoInfo>) {
        self.videos.insert(src.id(), info);
    }
}

/// 图片预览：限宽限高、居中、带细边框；右下角可拖动缩放。
///
/// 返回 `(响应, 拖动产生的新宽度)`：调用方把新宽度写回文档的
/// `{width=N}` 属性，下一帧就按新宽度显示。
/// 图片预览的右键：把「哪张图 + 在哪弹」交给 app 层画专用菜单。
/// 返回 None 表示这次右键不落在图片上（或还没松开）。
pub fn image_context_action(
    resp: &egui::Response,
    block: usize,
    no: usize,
    url: &str,
    ctx: &egui::Context,
) -> Option<Action> {
    if !resp.secondary_clicked() {
        return None;
    }
    let pos = ctx
        .input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()))
        .unwrap_or_else(|| resp.rect.left_top());
    Some(Action::ImageContextMenu(block, no, url.to_string(), pos))
}

/// 图片区域内按对齐方式摆放 `size` 大小的图片：靠左贴左缘、靠右贴右缘、居中对称。
fn aligned_image_rect(row: Rect, size: Vec2, align: crate::ast::Align) -> Rect {
    let x = match align {
        crate::ast::Align::Left => row.left(),
        crate::ast::Align::Center => row.center().x - size.x * 0.5,
        crate::ast::Align::Right => row.right() - size.x,
    };
    let y = row.top() + ((row.height() - size.y) * 0.5).max(0.0);
    Rect::from_min_size(Pos2::new(x, y), size)
}

/// 在图片下方画图注（居中 / 随图片对齐），返回占位响应供外层合并。
fn paint_caption(
    ui: &mut egui::Ui,
    caption: &str,
    align: crate::ast::Align,
    max_w: f32,
    theme: &Theme,
) -> Option<egui::Response> {
    if caption.trim().is_empty() {
        return None;
    }
    let wrap_w = (max_w * 0.82).max(120.0);
    let galley = ui.painter().layout(
        caption.trim().to_string(),
        FontId::proportional((theme.body * 0.86).max(10.5)),
        theme.dim,
        wrap_w,
    );
    let gap = 6.0;
    let h = galley.size().y + gap + 4.0;
    let (row, resp) = ui.allocate_exact_size(Vec2::new(max_w, h), Sense::hover());
    let x = match align {
        crate::ast::Align::Left => row.left(),
        crate::ast::Align::Center => row.center().x - galley.size().x * 0.5,
        crate::ast::Align::Right => row.right() - galley.size().x,
    };
    let x = x.clamp(row.left(), (row.right() - galley.size().x).max(row.left()));
    ui.painter()
        .galley(Pos2::new(x, row.top() + gap), galley, theme.dim);
    Some(resp)
}

/// 轻量骨架占位框：还没解码 / 视口外的图片先画一块灰色圆角占位，
/// 不触发任何解码或下载，滚动到视口附近后再由后台线程异步加载真实图片。
fn skeleton_preview(
    ui: &mut egui::Ui,
    theme: &Theme,
    max_w: f32,
    max_h: f32,
    width_attr: Option<u32>,
    align: crate::ast::Align,
    dims: Option<(u32, u32)>,
    label: Option<&str>,
) -> (egui::Response, Rect) {
    let skel_w = width_attr
        .map(|w| w as f32)
        .unwrap_or_else(|| (max_w * 0.72).min(560.0))
        .clamp(64.0, max_w.max(64.0));
    let skel_h = match dims {
        Some((w, h)) if w > 0 && h > 0 => {
            (skel_w * h as f32 / w as f32).clamp(72.0, max_h)
        }
        _ => 180.0f32.min(max_h).max(72.0),
    };
    let (row, resp) =
        ui.allocate_exact_size(Vec2::new(max_w, skel_h), Sense::click());
    let rect = aligned_image_rect(row, Vec2::new(skel_w, skel_h), align);
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, theme.code_bg);
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0, theme.border),
        egui::StrokeKind::Inside,
    );
    if let Some(text) = label {
        let f = theme.fmt(theme.body * 0.88);
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, f.font_id, theme.dim);
    } else {
        // 极简山形图片图标：比一行加载文字更轻，也一眼能看出这里是一张图。
        let c = rect.center();
        let ic = theme
            .dim
            .lerp_to_gamma(theme.code_bg, if theme.kind.is_dark() { 0.45 } else { 0.55 });
        let s = egui::Stroke::new(1.4, ic);
        let w = 34.0f32.min(rect.width() * 0.3);
        let h = w * 0.72;
        let r = Rect::from_center_size(c, Vec2::new(w, h));
        painter.rect_stroke(
            r,
            3.0,
            s,
            egui::StrokeKind::Inside,
        );
        painter.circle_filled(Pos2::new(r.left() + w * 0.28, r.top() + h * 0.30), (w * 0.07).max(1.2), ic);
        painter.line_segment(
            [
                Pos2::new(r.left() + w * 0.12, r.bottom() - h * 0.16),
                Pos2::new(r.left() + w * 0.42, r.top() + h * 0.52),
            ],
            s,
        );
        painter.line_segment(
            [
                Pos2::new(r.left() + w * 0.42, r.top() + h * 0.52),
                Pos2::new(r.left() + w * 0.62, r.bottom() - h * 0.30),
            ],
            s,
        );
        painter.line_segment(
            [
                Pos2::new(r.left() + w * 0.62, r.bottom() - h * 0.30),
                Pos2::new(r.left() + w * 0.78, r.top() + h * 0.62),
            ],
            s,
        );
        painter.line_segment(
            [
                Pos2::new(r.left() + w * 0.78, r.top() + h * 0.62),
                Pos2::new(r.right() - w * 0.12, r.bottom() - h * 0.16),
            ],
            s,
        );
    }
    (resp, rect)
}

/// 图片链接失效徽标：红框 + 左上角红色「图片链接失效」提示；
/// 由 app 层后台检测结果驱动，数据存在 `ctx.data` 里，不阻塞渲染。
fn paint_image_health_badge(
    ui: &egui::Ui,
    rect: Rect,
    url: &str,
    theme: &Theme,
    ctx: &egui::Context,
    resp: egui::Response,
) -> egui::Response {
    let Some(ImageLinkHealth::Failed(reason)) = image_link_health(ctx, url) else {
        return resp;
    };
    let danger = if theme.kind.is_dark() {
        Color32::from_rgb(248, 113, 113)
    } else {
        Color32::from_rgb(220, 38, 38)
    };
    let painter = ui.painter();
    painter.rect_stroke(
        rect.expand(1.0),
        4.0,
        Stroke::new(2.0, danger),
        egui::StrokeKind::Inside,
    );
    let mut short: String = reason.chars().take(18).collect();
    if reason.chars().count() > 18 {
        short.push('…');
    }
    let label = format!("图片链接失效 · {short}");
    let wrap = (rect.width() - 20.0).max(80.0);
    let galley = painter.layout(
        label,
        FontId::proportional(11.5),
        Color32::WHITE,
        wrap,
    );
    let pad = Vec2::new(7.0, 4.0);
    let size = galley.size() + pad * 2.0;
    let mut pos = rect.left_top() + Vec2::new(8.0, 8.0);
    pos.x = pos.x.min((rect.right() - size.x - 4.0).max(rect.left() + 4.0));
    pos.y = pos.y.min((rect.bottom() - size.y - 4.0).max(rect.top() + 4.0));
    let badge = Rect::from_min_size(pos, size);
    painter.rect_filled(badge, 4.0, danger);
    painter.galley(badge.min + pad, galley, Color32::WHITE);
    resp.on_hover_text(format!("图片链接检测失败：{reason}\n{url}"))
}

/// 图片预览：限宽限高、按对齐方式摆放、可选图注；边缘与右下角可拖动缩放。
///
/// - `align`：靠左 / 居中（默认）/ 靠右，来自 `<figure style="text-align: …">`；
/// - `caption`：`<figcaption>` 文本，画在图片下方；
/// - 返回 `(响应, 拖动产生的新宽度)`：调用方把新宽度写回源码，下一帧按新宽度显示。
///
/// 性能：本地图片走后台线程异步解码，视口外或刚进入视口的图片先画灰色骨架占位框，
/// 不再阻塞 UI 线程；远程图片同样延迟到视口附近才发起下载。
pub fn image_preview(
    ui: &mut egui::Ui,
    alt: &str,
    url: &str,
    theme: &Theme,
    ctx: &egui::Context,
    images: &mut ImageCache,
    base_dir: Option<&Path>,
    width_attr: Option<u32>,
    align: crate::ast::Align,
    caption: Option<&str>,
    grip: (usize, usize),
) -> (egui::Response, Option<u32>) {
    const LAZY_VIEWPORT_MARGIN: f32 = 200.0;
    let max_w = ui.available_width().max(80.0);
    // 预览不铺满整屏：宽度不超正文，高度最多占视口的六成。
    let max_h = (ui.clip_rect().height() * 0.6).max(160.0);
    let name = if alt.is_empty() { url } else { alt };
    let is_data = crate::data_uri::is_data_image(url);
    let is_remote = !is_data && crate::image_host::is_remote(url);
    // 当前块顶边是否在视口（上下各留一段余量）内：视口外的图片只画骨架，
    // 不解码、不下载；滚动靠近后自动开始异步加载。
    let near_viewport = {
        let clip = ui.clip_rect();
        let top = ui.cursor().top();
        top <= clip.bottom() + LAZY_VIEWPORT_MARGIN
            && top + 60.0 >= clip.top() - LAZY_VIEWPORT_MARGIN
    };
    let local_path = if is_remote || is_data {
        None
    } else {
        workspace::resolve(base_dir, url)
    };
    enum ViewState {
        Ready(egui::TextureHandle),
        Loading,
        Missing(String),
    }
    let state = if is_data {
        match images.data_uri_async(ctx, url, near_viewport) {
            ImageLoad::Ready(t) => ViewState::Ready(t),
            ImageLoad::Loading => ViewState::Loading,
            ImageLoad::Failed => ViewState::Missing(format!("内联图片无法解码：{name}")),
        }
    } else if is_remote {
        if !near_viewport {
            match images.remote_cached(url) {
                Some(Some(t)) => ViewState::Ready(t),
                _ => ViewState::Loading,
            }
        } else {
            match images.remote_texture(ctx, url) {
                Some(t) => ViewState::Ready(t),
                None if images.remote_loading(url) => ViewState::Loading,
                None => ViewState::Missing(format!("图片未找到：{name}")),
            }
        }
    } else {
        match local_path.as_deref() {
            None => ViewState::Missing(format!("图片未找到：{name}")),
            Some(path) => match images.local_async(ctx, path, near_viewport) {
                ImageLoad::Ready(t) => ViewState::Ready(t),
                ImageLoad::Loading => ViewState::Loading,
                ImageLoad::Failed => ViewState::Missing(format!("图片未找到：{name}")),
            },
        }
    };

    match state {
        ViewState::Ready(tex) => {
            let natural = tex.size_vec2();
            let aspect = (natural.x / natural.y.max(1.0)).max(0.01);
            // 默认按原始尺寸；有 width 属性（拖动缩放写回的）就按属性显示。
            let target_w = width_attr.map(|w| w as f32).unwrap_or(natural.x);
            let mut scale = (target_w / natural.x.max(1.0))
                .min(max_w / natural.x.max(1.0))
                .min(max_h / natural.y.max(1.0));
            // 最小宽度 48，但不要为了这个下限突破视口限制。
            let min_scale = (48.0 / natural.x.max(1.0))
                .min(max_w / natural.x.max(1.0))
                .min(max_h / natural.y.max(1.0));
            scale = scale.max(min_scale);
            let size = Vec2::new((natural.x * scale).max(16.0), (natural.y * scale).max(16.0));
            // 整行占满正文宽度，再按对齐方式摆放图片。
            let (row, resp) = ui.allocate_exact_size(Vec2::new(max_w, size.y), Sense::click());
            let rect = aligned_image_rect(row, size, align);
            let painter = ui.painter();
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            // 细边框：白色/浅色截图在浅色主题下不会和背景糊在一起。
            painter.rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.0, theme.border),
                egui::StrokeKind::Inside,
            );
            // 右下角缩放手柄：只在悬停（或正在拖）时显示，不打扰正常阅读。
            // 靠右对齐时右缘是固定锚点，缩放手柄改由左缘拖拽承担，不画右下角手柄。
            let show_grip = align != crate::ast::Align::Right;
            let grip_center = rect.max - Vec2::splat(9.0);
            let grip_rect = Rect::from_center_size(grip_center, Vec2::splat(18.0));
            let grip_resp = ui.interact(
                grip_rect,
                egui::Id::unique(("img_grip", grip.0, grip.1)),
                if show_grip { Sense::drag() } else { Sense::hover() },
            );
            let grip_resp = if show_grip {
                grip_resp.on_hover_cursor(egui::CursorIcon::ResizeNwSe)
            } else {
                grip_resp
            };
            // 左右边缘拖拽缩放：居中时两侧都可拖；靠左只拖右缘；靠右只拖左缘。
            let edge_h = size.y.clamp(28.0, 120.0);
            let left_edge = Rect::from_center_size(
                Pos2::new(rect.left(), rect.center().y),
                Vec2::new(12.0, edge_h),
            );
            let right_edge = Rect::from_center_size(
                Pos2::new(rect.right(), rect.center().y),
                Vec2::new(12.0, edge_h),
            );
            let allow_left = align != crate::ast::Align::Left;
            let allow_right = align != crate::ast::Align::Right;
            let left_resp = ui.interact(
                left_edge,
                egui::Id::unique(("img_edge_l", grip.0, grip.1)),
                if allow_left { Sense::drag() } else { Sense::hover() },
            );
            let right_resp = ui.interact(
                right_edge,
                egui::Id::unique(("img_edge_r", grip.0, grip.1)),
                if allow_right { Sense::drag() } else { Sense::hover() },
            );
            let dragging_edge = left_resp.dragged() || right_resp.dragged();
            let hovering = resp.hovered()
                || grip_resp.hovered()
                || grip_resp.dragged()
                || left_resp.hovered()
                || right_resp.hovered()
                || dragging_edge;
            if hovering {
                let p = ui.painter();
                if show_grip && (resp.hovered() || grip_resp.hovered() || grip_resp.dragged()) {
                    for k in 0..3 {
                        let off = 2.0 + k as f32 * 3.5;
                        p.line_segment(
                            [
                                Pos2::new(grip_center.x - 6.0 + off, grip_center.y + 6.0),
                                Pos2::new(grip_center.x + 6.0, grip_center.y + 6.0 - off),
                            ],
                            Stroke::new(1.4, theme.dim),
                        );
                    }
                }
                // 边缘滑块：细长圆角条，提示可以左右拖动改宽度。
                for (enabled, r, resp) in [
                    (allow_left, left_edge, &left_resp),
                    (allow_right, right_edge, &right_resp),
                ] {
                    if !enabled {
                        continue;
                    }
                    let active = resp.hovered() || resp.dragged();
                    if active {
                        let bar = Rect::from_center_size(
                            r.center(),
                            Vec2::new(4.0, 36.0f32.min(edge_h - 8.0).max(16.0)),
                        );
                        p.rect_filled(
                            bar,
                            egui::CornerRadius::same(2),
                            if resp.dragged() { theme.accent } else { theme.dim },
                        );
                    }
                    if resp.hovered() || resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                }
            }
            let limit = max_w.min(max_h * aspect).max(48.0);
            let mut resized = None;
            let target_from_pointer = |p: Pos2| -> f32 {
                match align {
                    crate::ast::Align::Center => ((p.x - row.center().x).abs()) * 2.0,
                    crate::ast::Align::Left => p.x - rect.left(),
                    crate::ast::Align::Right => rect.right() - p.x,
                }
            };
            if left_resp.dragged() || right_resp.dragged() {
                let p = left_resp
                    .interact_pointer_pos()
                    .or_else(|| right_resp.interact_pointer_pos());
                if let Some(p) = p {
                    let want = target_from_pointer(p);
                    let w = want.clamp(48.0, limit).round() as u32;
                    if width_attr != Some(w) {
                        resized = Some(w);
                    }
                }
            } else if show_grip && grip_resp.dragged() {
                if let Some(p) = grip_resp.interact_pointer_pos() {
                    // 居中：以中心为轴，指针到中心的距离 ×2 就是目标宽度；
                    // 靠左：左缘固定，宽度就是指针到左缘的距离。
                    let want = match align {
                        crate::ast::Align::Center => (p.x - row.center().x) * 2.0,
                        crate::ast::Align::Left => p.x - rect.left(),
                        crate::ast::Align::Right => rect.right() - p.x,
                    };
                    let w = want.clamp(48.0, limit).round() as u32;
                    if width_attr != Some(w) {
                        resized = Some(w);
                    }
                }
            }
            let mut out = paint_image_health_badge(ui, rect, url, theme, ctx, resp.on_hover_text(url));
            if let Some(cap) = paint_caption(ui, caption.unwrap_or(""), align, max_w, theme) {
                out = out.union(cap);
            }
            (out, resized)
        }
        ViewState::Loading => {
            let dims = local_path
                .as_deref()
                .and_then(|p| images.local_dims(p));
            let loading_label = if is_remote && near_viewport && images.remote_loading(url) {
                Some(format!("正在加载图片：{name}"))
            } else {
                None
            };
            let (resp, skel_rect) = skeleton_preview(
                ui,
                theme,
                max_w,
                max_h,
                width_attr,
                align,
                dims,
                loading_label.as_deref(),
            );
            let mut out =
                paint_image_health_badge(ui, skel_rect, url, theme, ctx, resp.on_hover_text(url));
            if let Some(cap) = paint_caption(ui, caption.unwrap_or(""), align, max_w, theme) {
                out = out.union(cap);
            }
            (out, None)
        }
        ViewState::Missing(label) => {
            let (row, resp) =
                ui.allocate_exact_size(Vec2::new(max_w, 56.0), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(row, 4.0, theme.code_bg);
            painter.rect_stroke(
                row,
                4.0,
                egui::Stroke::new(1.0, theme.border),
                egui::StrokeKind::Inside,
            );
            let f = theme.fmt(theme.body * 0.9);
            painter.text(
                row.center(),
                egui::Align2::CENTER_CENTER,
                label,
                f.font_id,
                theme.dim,
            );
            let mut out = paint_image_health_badge(ui, row, url, theme, ctx, resp.on_hover_text(url));
            if let Some(cap) = paint_caption(ui, caption.unwrap_or(""), align, max_w, theme) {
                out = out.union(cap);
            }
            (out, None)
        }
    }
}

/// data URI 很长，用作纹理名时取一个稳定短哈希即可。
fn data_uri_cache_key(url: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod lazy_tests {
    use super::*;

    fn temp_png(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("markd-lazy-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 120, 80, 255]))
            .save(&path)
            .expect("写入测试 PNG 失败");
        path
    }

    /// 视口外不允许加载时只返回 Loading 且不起解码线程；允许后后台解码成功，
    /// 尺寸缓存与失效重载都按预期工作。
    #[test]
    fn offscreen_image_stays_lazy_then_decodes_async_and_invalidates() {
        let path = temp_png("lazy.png");
        let ctx = egui::Context::default();
        let mut images = ImageCache::new();
        assert!(matches!(
            images.local_async(&ctx, &path, false),
            ImageLoad::Loading
        ));
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert!(
            matches!(images.local_async(&ctx, &path, false), ImageLoad::Loading),
            "未进入视口时不应触发任何解码"
        );
        assert!(images.local_dims(&path).is_none());

        assert!(matches!(
            images.local_async(&ctx, &path, true),
            ImageLoad::Loading
        ));
        let mut ready = false;
        for _ in 0..200 {
            if matches!(images.local_async(&ctx, &path, true), ImageLoad::Ready(_)) {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(ready, "后台线程应在允许后完成解码");
        assert_eq!(images.local_dims(&path), Some((64, 32)));

        // 即使又滑出视口，已解码缓存仍可直接用，不闪回骨架。
        assert!(matches!(
            images.local_async(&ctx, &path, false),
            ImageLoad::Ready(_)
        ));
        // 文件被替换后失效：重新进入 Loading 并再次解码。
        images.invalidate_local(&path);
        assert!(matches!(
            images.local_async(&ctx, &path, true),
            ImageLoad::Loading
        ));
        let _ = std::fs::remove_file(&path);
    }

    /// Base64 data URI 走后台异步解码，就绪后可直接渲染；失效链接会在图片上画醒目徽标。
    #[test]
    fn data_uri_decodes_async_and_failed_link_paints_badge() {
        let path = temp_png("inline-preview.png");
        let bytes = std::fs::read(&path).expect("读取测试图失败");
        let url = crate::data_uri::encode_data_uri("image/png", &bytes);
        let ctx = egui::Context::default();
        let mut images = ImageCache::new();
        assert!(matches!(
            images.data_uri_async(&ctx, &url, false),
            ImageLoad::Loading
        ));
        assert!(matches!(
            images.data_uri_async(&ctx, &url, true),
            ImageLoad::Loading
        ));
        let mut ready = false;
        for _ in 0..200 {
            if matches!(images.data_uri_async(&ctx, &url, true), ImageLoad::Ready(_)) {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(ready, "Base64 内联图片应在后台解码完成");

        let mut map = HashMap::new();
        map.insert(
            url.clone(),
            ImageLinkHealth::Failed("HTTP 404".to_string()),
        );
        set_image_link_health(&ctx, map);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            let mut ui = egui::Ui::new(
                root.ctx().clone(),
                egui::Id::unique("markd-inline-preview-test"),
                egui::UiBuilder::new(),
            );
            let theme = Theme::get(crate::theme::ThemeKind::Light);
            let _ = image_preview(
                &mut ui,
                "alt",
                &url,
                &theme,
                &ctx,
                &mut images,
                None,
                None,
                crate::ast::Align::Center,
                None,
                (0, 0),
            );
        });
        out.textures_delta.clear();
        let painted = out.shapes.iter().any(|cs| {
            matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains("图片链接失效"))
        });
        assert!(painted, "失效链接应在图片上绘制醒目的「图片链接失效」徽标");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_local_image_reports_failed_immediately() {
        let ctx = egui::Context::default();
        let mut images = ImageCache::new();
        let missing = std::env::temp_dir().join("markd-definitely-missing-image.png");
        let _ = std::fs::remove_file(&missing);
        assert!(matches!(
            images.local_async(&ctx, &missing, true),
            ImageLoad::Failed
        ));
    }
}
