//! 公式识别弹窗的运行状态：图片源、识别请求、模型准备与快捷键拦截。

use std::path::Path;

use egui::{Context, Rect, TextureHandle, TextureOptions};
use image::RgbaImage;

use crate::engine::download::{self, DownloadProgress};
use crate::engine::preprocess;
use crate::engine::service::{EngineEvent, EngineHandle};

/// 内置示例公式图片（编译期嵌入，离线可用）。
pub(crate) const SAMPLES: &[(&str, &[u8])] = &[
    (
        "欧拉公式",
        include_bytes!("../assets/samples/sample_euler.png"),
    ),
    (
        "一元二次方程求根公式",
        include_bytes!("../assets/samples/sample_quadratic.png"),
    ),
    ("质能方程", include_bytes!("../assets/samples/sample_emc2.png")),
];

/// 「插入文档」时的公式形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertMode {
    /// 行内公式 `$...$`。
    Inline,
    /// 独立公式块 `$$\n...\n$$`。
    Block,
}

/// 弹窗向宿主应用返回的操作结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OcrOutcome {
    /// 用户点击了「插入文档」。
    Insert { latex: String, mode: InsertMode },
}

/// 弹窗当前持有的图片与原始分辨率。
pub(crate) struct SourceImage {
    pub(crate) name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) texture: TextureHandle,
    pub(crate) tensor: Vec<f32>,
}

/// 顶部模型状态浮层的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelAction {
    DeleteCache,
    ShowLicense,
}

/// 弹窗状态，挂在 `App` 上长期持有。
///
/// 后台线程第一次 [`Self::prewarm`] 时启动（应用启动即预热）；
/// 模型缺失不会自动联网，只有用户打开弹窗或点击下载后才下载。
pub struct FormulaOcrState {
    pub(crate) service: Option<EngineHandle>,
    pub(crate) open: bool,
    pub(crate) opened_at: f64,

    pub(crate) ready: bool,
    pub(crate) preparing: bool,
    pub(crate) cancelling: bool,
    pub(crate) progress: DownloadProgress,
    pub(crate) error: Option<String>,
    pub(crate) cancelled: bool,
    pub(crate) model_deleted: bool,
    pub(crate) deleted_freed: u64,

    pub(crate) source: Option<SourceImage>,
    pub(crate) latex: String,
    pub(crate) recognizing: bool,
    pub(crate) request_seq: u64,
    pub(crate) pending_request: Option<u64>,
    pub(crate) recognize_when_ready: bool,
    pub(crate) last_elapsed_ms: Option<u64>,
    pub(crate) result_at: f64,
    pub(crate) edit_focus: bool,

    pub(crate) auto_copy: bool,
    pub(crate) insert_mode: InsertMode,
    pub(crate) copied_at: Option<f64>,
    pub(crate) message: Option<(String, bool, f64)>,

    pub(crate) model_menu_open: bool,
    pub(crate) model_menu_anchor: Option<Rect>,
    pub(crate) delete_confirm: bool,
    pub(crate) license_open: bool,
    pub(crate) sample_index: usize,
}

impl Default for FormulaOcrState {
    fn default() -> Self {
        Self {
            service: None,
            open: false,
            opened_at: 0.0,
            ready: false,
            preparing: false,
            cancelling: false,
            progress: DownloadProgress::default(),
            error: None,
            cancelled: false,
            model_deleted: false,
            deleted_freed: 0,
            source: None,
            latex: String::new(),
            recognizing: false,
            request_seq: 0,
            pending_request: None,
            recognize_when_ready: false,
            last_elapsed_ms: None,
            result_at: 0.0,
            edit_focus: false,
            auto_copy: false,
            insert_mode: InsertMode::Block,
            copied_at: None,
            message: None,
            model_menu_open: false,
            model_menu_anchor: None,
            delete_confirm: false,
            license_open: false,
            sample_index: 0,
        }
    }
}

impl FormulaOcrState {
    pub fn new() -> Self {
        Self::default()
    }

    /// 启动后台服务线程并尝试预热本地已缓存的模型（只读本地，不联网）。
    ///
    /// 应用启动时调用一次；重复调用无副作用。
    pub fn prewarm(&mut self, ctx: &Context) {
        if self.service.is_none() {
            self.service = Some(EngineHandle::spawn(ctx.clone(), true));
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 打开公式识别弹窗。
    pub fn open(&mut self, ctx: &Context) {
        self.prewarm(ctx);
        if self.open {
            return;
        }
        self.open = true;
        self.opened_at = ctx.input(|i| i.time);
        self.model_menu_open = false;
        self.delete_confirm = false;
        self.license_open = false;
        self.edit_focus = true;
        self.message = None;

        if !self.ready && !self.preparing {
            if self.model_deleted {
                // 用户主动删除了缓存：不自动重新下载，等用户点按钮。
                if self.cancelled {
                    self.show_cancelled_prompt();
                }
            } else if self.error.is_some() || !self.cancelled {
                // 首次打开或上次失败后重新打开：自动开始下载/加载。
                self.begin_prepare();
            }
        }
        ctx.request_repaint();
    }

    /// 关闭弹窗（不打断后台下载；已发起识别结果会在下次打开时补齐）。
    pub fn close(&mut self) {
        self.open = false;
        self.model_menu_open = false;
        self.delete_confirm = false;
        self.license_open = false;
        self.recognize_when_ready = false;
    }

    fn show_cancelled_prompt(&mut self) {
        self.preparing = false;
        self.error = None;
        self.cancelled = true;
    }

    pub(crate) fn begin_prepare(&mut self) {
        self.model_deleted = false;
        self.cancelled = false;
        self.error = None;
        self.cancelling = false;
        self.deleted_freed = 0;
        self.preparing = true;
        self.progress = DownloadProgress {
            label: "正在检查本地模型…".to_string(),
            done: 0,
            total: download::download_total_bytes(),
        };
        if let Some(svc) = self.service.as_mut() {
            svc.ensure_ready();
        }
    }

    pub(crate) fn cancel_prepare(&mut self) {
        if let Some(svc) = self.service.as_mut() {
            svc.cancel_download();
        }
        if self.preparing {
            self.cancelling = true;
            self.progress.label = "正在取消下载…".to_string();
        }
    }

    pub(crate) fn delete_model_cache(&mut self) {
        if let Some(svc) = self.service.as_mut() {
            svc.delete_model();
        }
        self.model_menu_open = false;
        self.delete_confirm = false;
    }

    /// 处理打开/关闭期间积压的后台事件。
    pub(crate) fn poll_events(&mut self, ctx: &Context) -> bool {
        let mut events = Vec::new();
        if let Some(svc) = self.service.as_ref() {
            while let Ok(evt) = svc.events.try_recv() {
                events.push(evt);
            }
        }
        let mut changed = false;
        for evt in events {
            changed = true;
            match evt {
                EngineEvent::Progress(p) => {
                    // 预热阶段仅在弹窗打开且尚未 ready 时显示进度。
                    self.progress = p;
                    if !self.ready {
                        self.preparing = true;
                        self.cancelling = false;
                    }
                }
                EngineEvent::Ready => {
                    let was_ready = self.ready;
                    self.ready = true;
                    self.preparing = false;
                    self.cancelling = false;
                    self.error = None;
                    self.cancelled = false;
                    self.model_deleted = false;
                    if !was_ready {
                        self.message = None;
                    }
                    if self.recognize_when_ready && self.source.is_some() && !self.recognizing {
                        self.recognize_when_ready = false;
                        self.start_request(ctx);
                    }
                }
                EngineEvent::Result {
                    request_id,
                    latex,
                    elapsed_ms,
                } => {
                    if self.pending_request == Some(request_id) {
                        self.pending_request = None;
                        self.recognizing = false;
                        self.last_elapsed_ms = Some(elapsed_ms);
                        self.result_at = ctx.input(|i| i.time);
                        let clean = normalize_latex(&latex);
                        if clean.is_empty() {
                            self.latex.clear();
                            self.message = Some((
                                "未识别到公式，请更换图片或手动输入".to_string(),
                                true,
                                self.result_at,
                            ));
                        } else {
                            self.latex = clean;
                            self.message = Some((
                                format!("识别完成 · 耗时 {elapsed_ms} ms · 可直接编辑后插入"),
                                false,
                                self.result_at,
                            ));
                            self.edit_focus = true;
                            if self.auto_copy {
                                ctx.copy_text(self.latex.clone());
                                self.copied_at = Some(self.result_at);
                            }
                        }
                    }
                }
                EngineEvent::Error {
                    request_id,
                    message,
                    cancelled,
                } => {
                    match request_id {
                        Some(id) => {
                            if self.pending_request == Some(id) {
                                self.pending_request = None;
                                self.recognizing = false;
                                self.message = Some((
                                    format!("识别失败：{message}。请重试或手动输入"),
                                    true,
                                    ctx.input(|i| i.time),
                                ));
                            }
                        }
                        None => {
                            self.cancelling = false;
                            if cancelled {
                                self.preparing = false;
                                self.cancelled = true;
                                self.error = None;
                            } else {
                                self.preparing = false;
                                self.cancelled = false;
                                self.error = Some(message);
                            }
                        }
                    }
                }
                EngineEvent::ModelDeleted { freed } => {
                    self.ready = false;
                    self.preparing = false;
                    self.cancelling = false;
                    self.model_deleted = true;
                    self.deleted_freed = freed;
                    self.cancelled = false;
                    self.error = None;
                    self.pending_request = None;
                    self.recognizing = false;
                    self.recognize_when_ready = false;
                    self.progress = DownloadProgress::default();
                    self.message = None;
                }
            }
        }
        changed
    }

    /// 载入一张原始 RGBA 图片，预处理并（在就绪时）自动发起识别。
    pub(crate) fn load_rgba(&mut self, ctx: &Context, rgba: RgbaImage, name: &str) {
        let prepared = match preprocess::prepare_rgba(&rgba) {
            Ok(p) => p,
            Err(e) => {
                self.message = Some((
                    format!("无法处理图片：{e}"),
                    true,
                    ctx.input(|i| i.time),
                ));
                return;
            }
        };
        let texture = make_preview_texture(ctx, &rgba, name);
        self.source = Some(SourceImage {
            name: name.to_string(),
            width: rgba.width(),
            height: rgba.height(),
            texture,
            tensor: prepared.tensor,
        });
        self.latex.clear();
        self.recognizing = false;
        self.pending_request = None;
        self.last_elapsed_ms = None;
        self.result_at = 0.0;
        self.copied_at = None;
        self.message = None;
        self.edit_focus = false;

        if self.ready {
            self.start_request(ctx);
        } else {
            self.recognize_when_ready = true;
        }
    }

    pub(crate) fn load_bytes(&mut self, ctx: &Context, bytes: &[u8], name: &str) {
        match preprocess::decode_image(bytes) {
            Ok(rgba) => self.load_rgba(ctx, rgba, name),
            Err(_) => {
                self.message = Some((
                    "无法读取这张图片，请确认它是有效的 PNG / JPG / WebP 图片".to_string(),
                    true,
                    ctx.input(|i| i.time),
                ));
            }
        }
    }

    pub(crate) fn load_path(&mut self, ctx: &Context, path: &Path) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("图片")
            .to_string();
        match std::fs::read(path) {
            Ok(bytes) => {
                if bytes.len() > 40 * 1024 * 1024 {
                    self.message = Some((
                        "图片文件过大（超过 40 MB），请先压缩后再试".to_string(),
                        true,
                        ctx.input(|i| i.time),
                    ));
                    return;
                }
                self.load_bytes(ctx, &bytes, &name);
            }
            Err(e) => {
                self.message = Some((
                    format!("读取图片失败：{e}"),
                    true,
                    ctx.input(|i| i.time),
                ));
            }
        }
    }

    pub(crate) fn pick_file(&mut self, ctx: &Context) {
        let picked = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .pick_file();
        if let Some(path) = picked {
            self.load_path(ctx, &path);
        }
        ctx.request_repaint();
    }

    pub(crate) fn paste_clipboard(&mut self, ctx: &Context) -> bool {
        if let Some(rgba) = clipboard_image() {
            self.load_rgba(ctx, rgba, "剪贴板图片");
            true
        } else {
            self.message = Some((
                "剪贴板里没有图片，请先截图或复制一张公式图片".to_string(),
                true,
                ctx.input(|i| i.time),
            ));
            false
        }
    }

    pub(crate) fn load_sample(&mut self, ctx: &Context) {
        if SAMPLES.is_empty() {
            return;
        }
        let idx = self.sample_index % SAMPLES.len();
        self.sample_index = (idx + 1) % SAMPLES.len();
        let (name, bytes) = SAMPLES[idx];
        self.load_bytes(ctx, bytes, &format!("示例 · {name}"));
    }

    pub(crate) fn start_request(&mut self, ctx: &Context) {
        if !self.ready {
            self.recognize_when_ready = true;
            return;
        }
        let Some(source) = self.source.as_ref() else {
            return;
        };
        let Some(svc) = self.service.as_mut() else {
            return;
        };
        self.request_seq = self.request_seq.wrapping_add(1);
        let id = self.request_seq;
        self.pending_request = Some(id);
        self.recognizing = true;
        self.last_elapsed_ms = None;
        self.result_at = 0.0;
        self.copied_at = None;
        self.message = None;
        let _ = ctx;
        svc.recognize(id, source.tensor.clone());
    }

    pub(crate) fn retry_recognition(&mut self, ctx: &Context) {
        if self.source.is_none() || self.recognizing {
            return;
        }
        if self.ready {
            self.start_request(ctx);
        } else {
            self.recognize_when_ready = true;
            self.begin_prepare();
        }
    }

    pub(crate) fn clear_all(&mut self) {
        self.source = None;
        self.latex.clear();
        self.recognizing = false;
        self.pending_request = None;
        self.last_elapsed_ms = None;
        self.result_at = 0.0;
        self.copied_at = None;
        self.message = None;
        self.edit_focus = false;
        self.delete_confirm = false;
        self.model_menu_open = false;
    }

    pub(crate) fn copy_latex(&mut self, ctx: &Context) {
        let text = normalize_latex(&self.latex);
        if text.is_empty() {
            return;
        }
        ctx.copy_text(text);
        self.copied_at = Some(ctx.input(|i| i.time));
    }

    /// 供顶部模型管理浮层使用：缓存目录与占用。
    pub(crate) fn cache_info() -> (String, u64) {
        let dir = download::model_dir();
        (dir.display().to_string(), download::cached_model_bytes())
    }
}

/// 去掉模型偶尔带出的外层 `$...$` / `$$...$$` 定界符，便于编辑、预览和插入。
pub(crate) fn normalize_latex(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    loop {
        let trimmed = s.trim();
        if trimmed.len() >= 4 && trimmed.starts_with("$$") && trimmed.ends_with("$$") {
            s = trimmed[2..trimmed.len() - 2].trim().to_string();
        } else if trimmed.len() >= 2 && trimmed.starts_with('$') && trimmed.ends_with('$') {
            s = trimmed[1..trimmed.len() - 1].trim().to_string();
        } else {
            return trimmed.to_string();
        }
    }
}

/// 预览用：从用户编辑中的文本提取可交给 RaTeX 的纯公式。
pub(crate) fn preview_tex(latex: &str) -> String {
    normalize_latex(latex)
}

fn make_preview_texture(ctx: &Context, rgba: &RgbaImage, name: &str) -> TextureHandle {
    const MAX_EDGE: u32 = 1100;
    let (w, h) = (rgba.width().max(1), rgba.height().max(1));
    let thumb = if w > MAX_EDGE || h > MAX_EDGE {
        let scale = MAX_EDGE as f32 / w.max(h) as f32;
        let tw = ((w as f32 * scale).round() as u32).max(1);
        let th = ((h as f32 * scale).round() as u32).max(1);
        image::imageops::resize(rgba, tw, th, image::imageops::FilterType::Triangle)
    } else {
        rgba.clone()
    };
    let color = egui::ColorImage::from_rgba_unmultiplied(
        [thumb.width() as usize, thumb.height() as usize],
        thumb.as_raw(),
    );
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(16)
        .collect();
    ctx.load_texture(
        format!("formula_ocr_source_{safe}"),
        color,
        TextureOptions::LINEAR,
    )
}

/// 从系统剪贴板读取图片（截图 / 复制的图片 / 访达复制的图片文件）。
pub(crate) fn clipboard_image() -> Option<RgbaImage> {
    let mut clip = arboard::Clipboard::new().ok()?;
    if let Ok(list) = clip.get().file_list() {
        for path in list {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif") {
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(rgba) = preprocess::decode_image(&bytes) {
                        return Some(rgba);
                    }
                }
            }
        }
    }
    let data = clip.get_image().ok()?;
    let (w, h) = (data.width as u32, data.height as u32);
    RgbaImage::from_raw(w, h, data.bytes.into_owned())
}
