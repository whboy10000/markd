//! 超大 Markdown 文档的后台加载与进度浮层。
//!
//! 1000 万字级文档直接在主线程读取/解析会让窗口冻结数秒。这里把 mmap、并行解析、
//! 大纲与折叠恢复整套流程搬到后台线程，界面只负责画一个与主题一致的进度卡片；
//! 进度走完后才把标签页挂进编辑器，拖入文件与「打开方式」打开都走同一条路径。

use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

/// 约 1000 万字：ASCII 文本约 10 MB；中文按 UTF-8 三字节会更早触发。
/// 达到这个体量才走后台加载 + 进度条，小文件保持原来的即时打开。
pub(super) const LARGE_FILE_LOAD_THRESHOLD_BYTES: u64 = 10_000_000;

/// 后台加载完成后交给界面线程的结果。
pub(super) struct LoadedDocument {
    pub doc: Document,
    pub outline: Vec<OutlineItem>,
    pub folded: HashSet<usize>,
}

/// 一次进行中的大文档加载。
pub(super) struct DocumentLoading {
    pub path: PathBuf,
    pub size_bytes: u64,
    /// 0..=1000 的当前真实进度（由后台线程与解析回调写入）。
    progress: Arc<AtomicU32>,
    /// 0 读取校验 / 1 解析 / 2 大纲与视图 / 3 完成。
    stage: Arc<AtomicU8>,
    rx: mpsc::Receiver<Result<LoadedDocument, String>>,
    /// 界面侧平滑后的显示进度 0.0..=1.0。
    shown: f32,
    /// 后台已完成的结果（先收下，等进度条平滑走到 100% 再切标签页）。
    ready: Option<Result<LoadedDocument, String>>,
    ready_at: Option<std::time::Instant>,
}

impl DocumentLoading {
    fn start(path: PathBuf) -> Self {
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let progress = Arc::new(AtomicU32::new(20));
        let stage = Arc::new(AtomicU8::new(0));
        let (tx, rx) = mpsc::channel();
        let thread_path = path.clone();
        let p = progress.clone();
        let s = stage.clone();
        std::thread::spawn(move || {
            let set_progress = |f: f32| {
                let v = (f.clamp(0.0, 1.0) * 1000.0).round() as u32;
                p.fetch_max(v, Ordering::Relaxed);
            };
            let result = Document::open_path_with_progress(&thread_path, |f| {
                let f = f.clamp(0.0, 1.0);
                // mmap 校验只占最先一小段，之后都是 Markdown 解析与统计。
                let st = if f < 0.09 { 0u8 } else { 1u8 };
                s.fetch_max(st, Ordering::Relaxed);
                set_progress(0.02 + 0.82 * f);
            })
            .map_err(|e| format!("打开失败: {e}"))
            .and_then(|doc| {
                s.store(2, Ordering::Relaxed);
                set_progress(0.88);
                let outline = doc.outline();
                set_progress(0.93);
                let folded = crate::editor::load_folds(&thread_path, &doc);
                set_progress(0.98);
                s.store(3, Ordering::Relaxed);
                Ok(LoadedDocument {
                    doc,
                    outline,
                    folded,
                })
            });
            let _ = tx.send(result);
        });
        Self {
            path,
            size_bytes,
            progress,
            stage,
            rx,
            shown: 0.0,
            ready: None,
            ready_at: None,
        }
    }

    fn target(&self) -> f32 {
        if self.ready.is_some() {
            1.0
        } else {
            self.progress.load(Ordering::Relaxed) as f32 / 1000.0
        }
    }

    fn stage_label(&self) -> &'static str {
        match self.stage.load(Ordering::Relaxed) {
            0 => "正在读取并校验文件…",
            1 => "正在解析 Markdown…",
            2 => "正在生成大纲与视图…",
            _ => "即将打开…",
        }
    }
}

/// 是否达到需要展示加载进度条的体量。
pub(super) fn should_show_load_progress(path: &Path) -> bool {
    path.is_file()
        && std::fs::metadata(path)
            .map(|m| is_large_document_len(m.len()))
            .unwrap_or(false)
}

pub(super) fn is_large_document_len(bytes: u64) -> bool {
    bytes >= LARGE_FILE_LOAD_THRESHOLD_BYTES
}

fn short_name(name: &str, max_chars: usize) -> String {
    let count = name.chars().count();
    if count <= max_chars {
        return name.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let head: String = name.chars().take(keep * 2 / 3).collect();
    let tail: String = name.chars().skip(count - (keep - keep * 2 / 3)).collect();
    format!("{head}…{tail}")
}

fn format_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    }
}

impl MarkdApp {
    /// 发起后台加载（同一时间只保留最新一次请求）。
    pub(super) fn start_document_load(&mut self, path: PathBuf) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        self.loading_doc = Some(DocumentLoading::start(path));
        self.status = format!("正在加载 {name}…");
    }

    /// 每帧轮询后台加载线程：推进平滑进度，完成后等进度条走到 100% 再打开标签页。
    pub(super) fn poll_document_load(&mut self, ctx: &egui::Context) {
        let Some(job) = self.loading_doc.as_mut() else {
            return;
        };
        if job.ready.is_none() {
            match job.rx.try_recv() {
                Ok(res) => {
                    job.ready = Some(res);
                    job.ready_at = Some(std::time::Instant::now());
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    job.ready = Some(Err("打开失败: 后台加载线程意外退出".to_string()));
                    job.ready_at = Some(std::time::Instant::now());
                }
            }
        }
        let target = job.target();
        // 进度条平滑追赶真实进度：不会一帧猛跳，也不会在解析等待时卡死不动；
        // 后台已经完成时加速收尾，只在满格停留一小会儿让用户看清「加载完了」。
        let diff = target - job.shown;
        job.shown = if job.ready.is_some() {
            (job.shown + diff * 0.55 + 0.02).min(target)
        } else if diff > 0.0 {
            (job.shown + diff * 0.32 + 0.0015).min(target)
        } else {
            target
        };
        let finished = job.ready.is_some()
            && job.shown >= 0.995
            && job
                .ready_at
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(90));
        if !finished {
            ctx.request_repaint_after(Duration::from_millis(16));
            return;
        }
        let job = self.loading_doc.take().expect("已确认存在加载任务");
        match job.ready.expect("已确认后台结果就绪") {
            Ok(loaded) => self.install_loaded_document(job.path, loaded),
            Err(e) => {
                if self.pending_cloud_upload_after_open.as_deref() == Some(job.path.as_path()) {
                    self.pending_cloud_upload_after_open = None;
                }
                self.status = e;
            }
        }
        ctx.request_repaint();
    }

    /// 把后台加载好的文档挂成新标签页（与同步 `open_file` 收尾保持一致）。
    pub(super) fn install_loaded_document(&mut self, path: PathBuf, loaded: LoadedDocument) {
        self.home = false;
        self.push_recent(&path);
        if self.active < self.tabs.len() {
            self.stash_active();
        }
        let editor = EditorState {
            focus_req: Some(0),
            folded: loaded.folded,
            ..Default::default()
        };
        let uid = self.next_tab_uid();
        let doc_rev = loaded.doc.rev;
        let doc_source = loaded.doc.source();
        self.tabs.push(Tab {
            uid,
            kind: TabKind::Document,
            path: Some(path.clone()),
            seq: 0,
            state: Some(TabState {
                doc: loaded.doc,
                editor,
                outline: loaded.outline,
                stats: Default::default(),
            }),
        });
        let i = self.tabs.len() - 1;
        self.load_tab(i);
        // 只有打开的文档本身带书签时才弹右上角书签浮卡；没有书签的普通文章
        // 不再空白占用 4.5 秒。`bookmark_count` 只扫含 `<a` 的块，大文档也很快。
        self.bookmark_tip_pending = crate::anchor::bookmark_count(&self.doc.blocks) > 0;
        self.refresh_stats();
        self.refresh_tree();
        self.config.last_file = Some(path.to_string_lossy().to_string());
        // 本地 Markdown 文档纳入周期云同步（云盘工作副本 / 同步文件夹内的路径会被状态层跳过）。
        self.cloud.observe_local_doc(&path);
        // 打开本地文件时若内容等于上次成功上传的版本，云朵直接恢复绿色对齐态。
        self.cloud
            .align_tab_with_saved_local_doc(uid, &path, doc_rev, doc_source.as_bytes());
        // 「上传并打开」遇到超大文档：标签页挂好后再发起上传。
        if self.pending_cloud_upload_after_open.as_deref() == Some(path.as_path()) {
            self.pending_cloud_upload_after_open = None;
            let idx = self.tabs.len().saturating_sub(1);
            if idx == self.active {
                self.upload_tab_to_cloud(idx);
            }
        }
        self.apply_outline_mode(super::lifecycle::OutlineScene::OpenDocument);
        self.config.save();
    }

    /// 加载浮层：居中卡片 + 圆角进度条，盖住全窗并拦截点击，避免加载中误操作。
    pub(super) fn show_document_loading_overlay(&self, ctx: &egui::Context) {
        let Some(job) = self.loading_doc.as_ref() else {
            return;
        };
        // 拖入文件 / 打开命令可能在本帧 poll 之后才发起加载：这里再挂一次重绘，
        // 确保进度条动画不会停在第一帧。
        ctx.request_repaint_after(Duration::from_millis(16));
        let screen = ctx.content_rect();
        if !screen.is_positive() {
            return;
        }
        let theme = &self.theme;
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let shown = job.shown.clamp(0.0, 1.0);
        let pct = (shown * 100.0).round().clamp(0.0, 100.0) as i32;
        let file_name = job
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| job.path.display().to_string());
        let file_line = if job.size_bytes > 0 {
            format!(
                "{} · {}",
                short_name(&file_name, 36),
                format_size(job.size_bytes)
            )
        } else {
            short_name(&file_name, 36)
        };
        let stage = job.stage_label();
        let card_w = 440.0_f32.min((screen.width() - 48.0).max(280.0));
        let card_h = 154.0_f32;
        egui::Area::new(egui::Id::unique("markd_document_loading_overlay"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                let (full, _) =
                    ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
                let p = ui.painter();
                let dim = if dark {
                    Color32::from_rgba_unmultiplied(5, 4, 12, 150)
                } else {
                    Color32::from_rgba_unmultiplied(28, 22, 48, 62)
                };
                p.rect_filled(full, 0.0, dim);
                let card = egui::Rect::from_center_size(full.center(), egui::vec2(card_w, card_h));
                // 轻量贴底投影，和快捷栏的克制阴影口径一致。
                let shadow = if dark { (2, 2, 10) } else { (38, 26, 78) };
                for (dy, grow, a) in [(4.0, 1.0, 30u8), (9.0, 4.0, 16u8)] {
                    p.rect_filled(
                        card.translate(egui::vec2(0.0, dy)).expand(grow),
                        19.0 + grow,
                        Color32::from_rgba_unmultiplied(shadow.0, shadow.1, shadow.2, a),
                    );
                }
                let card_bg = if dark {
                    Color32::from_rgb(0x23, 0x1e, 0x33)
                } else {
                    Color32::from_rgb(0xff, 0xff, 0xff)
                };
                p.rect_filled(card, 18.0, card_bg);
                p.rect_stroke(
                    card,
                    18.0,
                    egui::Stroke::new(1.0, theme.border),
                    egui::StrokeKind::Inside,
                );
                let pad = 24.0;
                let left = card.left() + pad;
                let right = card.right() - pad;
                // 左上角小文档图标：一张带折角的淡色纸片。
                let icon_rect = egui::Rect::from_min_size(
                    egui::pos2(left, card.top() + 22.0),
                    egui::vec2(26.0, 26.0),
                );
                let icon_bg = if dark {
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        42,
                    )
                } else {
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        24,
                    )
                };
                p.rect_filled(icon_rect, 8.0, icon_bg);
                // 文档线条
                let ink = theme.accent;
                let lx = icon_rect.left() + 8.0;
                let ly = icon_rect.top() + 7.0;
                p.rect_stroke(
                    egui::Rect::from_min_size(egui::pos2(lx, ly), egui::vec2(11.0, 13.0)),
                    2.5,
                    egui::Stroke::new(1.4, ink),
                    egui::StrokeKind::Inside,
                );
                for k in 0..3 {
                    let y = ly + 3.8 + k as f32 * 3.0;
                    p.line_segment(
                        [egui::pos2(lx + 3.0, y), egui::pos2(lx + 8.0, y)],
                        egui::Stroke::new(1.1, ink),
                    );
                }
                p.text(
                    egui::pos2(left + 38.0, card.top() + 19.0),
                    egui::Align2::LEFT_TOP,
                    "正在打开文档",
                    egui::FontId::proportional(15.0),
                    theme.text,
                );
                p.text(
                    egui::pos2(left + 38.0, card.top() + 40.0),
                    egui::Align2::LEFT_TOP,
                    &file_line,
                    egui::FontId::proportional(11.5),
                    theme.dim,
                );
                let bar_label_y = card.top() + 92.0;
                p.text(
                    egui::pos2(left, bar_label_y),
                    egui::Align2::LEFT_CENTER,
                    stage,
                    egui::FontId::proportional(12.0),
                    theme.dim,
                );
                p.text(
                    egui::pos2(right, bar_label_y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{pct}%"),
                    egui::FontId::proportional(12.0),
                    theme.accent,
                );
                let track = egui::Rect::from_min_size(
                    egui::pos2(left, card.top() + 112.0),
                    egui::vec2(right - left, 6.0),
                );
                let track_bg = if dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 24)
                } else {
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        28,
                    )
                };
                p.rect_filled(track, 3.0, track_bg);
                if shown > 0.0 {
                    let fw = (track.width() * shown).max(6.0).min(track.width());
                    let fill = egui::Rect::from_min_size(track.min, egui::vec2(fw, track.height()));
                    p.rect_filled(fill, 3.0, theme.accent);
                    // 进度头一点高光，让慢速推进时也能看出在流动。
                    let head_x = fill.right() - 3.0;
                    if fw > 9.0 {
                        p.circle_filled(egui::pos2(head_x, fill.center().y), 1.6, Color32::WHITE);
                    }
                }
            });
    }
}
