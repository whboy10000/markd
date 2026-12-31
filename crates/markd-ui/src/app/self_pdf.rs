//! 自研 PDF 引擎的异步调度与界面层。
//!
//! 与浏览器打印（`pdf_export.rs`）完全独立：
//! 1. 点击「自研PDF」→ 主线程用 rfd 选保存路径；
//! 2. 后台线程跑 `markd-core-pdf` 五层管线，边跑边回传阶段/百分比；
//! 3. 窗口居中显示阻塞式进度卡片，完成或失败才解除阻塞。

use super::*;
use markd_core_pdf::ExportRequest;
use markd_core_pdf::config::{ExportProgress, PaperSize, SelfPdfOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

enum Msg {
    Progress(ExportProgress),
    Done(Result<PathBuf, String>),
}

/// 「自研 PDF」导出设置弹窗状态；选项持久化到 `~/.markd/self_pdf.json`。
pub(crate) struct SelfPdfDialogState {
    pub(super) options: SelfPdfOptions,
    pub(super) target: String,
    pub(super) error: String,
    pub(super) margin_top_mm: f32,
    pub(super) margin_right_mm: f32,
    pub(super) margin_bottom_mm: f32,
    pub(super) margin_left_mm: f32,
}

impl SelfPdfDialogState {
    fn new(options: SelfPdfOptions, target: String) -> Self {
        let to_mm = |pt: f32| (pt * 25.4 / 72.0).max(0.0);
        let m = &options.margins;
        Self {
            margin_top_mm: to_mm(m.top),
            margin_right_mm: to_mm(m.right),
            margin_bottom_mm: to_mm(m.bottom),
            margin_left_mm: to_mm(m.left),
            options,
            target,
            error: String::new(),
        }
    }

    pub(super) fn sync_margins_to_options(&mut self) {
        let to_pt = |mm: f32| (mm * 72.0 / 25.4).max(0.0);
        self.options.margins.top = to_pt(self.margin_top_mm);
        self.options.margins.right = to_pt(self.margin_right_mm);
        self.options.margins.bottom = to_pt(self.margin_bottom_mm);
        self.options.margins.left = to_pt(self.margin_left_mm);
    }
}

pub(crate) struct SelfPdfExport {
    generation: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    rx: Option<Receiver<Msg>>,
    busy: bool,
    file_name: String,
    stage: String,
    /// 后台回传的实际进度（0..100）。
    actual: f32,
    /// 平滑展示的进度 0.0..=1.0。
    shown: f32,
    started_at: Option<Instant>,
    ready: Option<(Instant, Result<PathBuf, String>)>,
    /// 失败提示（居中阻塞弹窗，点「知道了」关闭）。
    pub(super) error: Option<String>,
    /// 成功提示：导出完成后打开的文件路径（供状态栏与可选自动打开）。
    pub(super) finished_path: Option<PathBuf>,
    /// 导出设置弹窗；Some 时打开，None 时关闭。
    pub(super) dialog: Option<SelfPdfDialogState>,
    /// 测试装配里关闭落盘，避免污染用户真实配置。
    persist: bool,
}

impl SelfPdfExport {
    pub(super) fn new() -> Self {
        Self {
            generation: Arc::new(AtomicU64::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
            rx: None,
            busy: false,
            file_name: String::new(),
            stage: String::new(),
            actual: 0.0,
            shown: 0.0,
            started_at: None,
            ready: None,
            error: None,
            finished_path: None,
            dialog: None,
            persist: true,
        }
    }

    pub(super) fn is_busy(&self) -> bool {
        self.busy
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// 打开设置弹窗：回填上次保存的选项与当前文档默认导出路径。
    pub(super) fn open_dialog(&mut self, doc: &crate::document::Document) {
        if self.busy {
            return;
        }
        let path = crate::workspace::Config::dir().join("self_pdf.json");
        let options = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<SelfPdfOptions>(&text).ok())
            .unwrap_or_default();
        let target = match doc.path.as_deref() {
            Some(p) => p.with_extension("pdf"),
            None => std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("untitled.pdf"),
        };
        self.error = None;
        self.finished_path = None;
        self.dialog = Some(SelfPdfDialogState::new(
            options,
            target.to_string_lossy().to_string(),
        ));
    }

    pub(super) fn save_dialog_options(&self, options: &SelfPdfOptions) {
        if !self.persist {
            return;
        }
        let dir = crate::workspace::Config::dir();
        if std::fs::create_dir_all(&dir).is_ok()
            && let Ok(json) = serde_json::to_string_pretty(options)
        {
            let _ = std::fs::write(dir.join("self_pdf.json"), json);
        }
    }

    pub(super) fn stage(&self) -> &str {
        if self.stage.is_empty() {
            "正在排版"
        } else {
            &self.stage
        }
    }

    pub(super) fn file_name(&self) -> &str {
        &self.file_name
    }

    pub(super) fn progress(&self) -> f32 {
        self.shown.clamp(0.0, 1.0)
    }

    pub(super) fn start(&mut self, request: ExportRequest, target: PathBuf, ctx: &egui::Context) {
        let generation_id = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.cancel.store(false, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.error = None;
        self.finished_path = None;
        self.file_name = target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "document.pdf".to_string());
        self.stage = "准备样式与字体".to_string();
        self.actual = 1.0;
        self.shown = 0.0;
        self.started_at = Some(Instant::now());
        self.ready = None;

        let token = Arc::clone(&self.generation);
        let cancel = Arc::clone(&self.cancel);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let cancelled =
                || token.load(Ordering::SeqCst) != generation_id || cancel.load(Ordering::SeqCst);
            let tx_progress = tx.clone();
            let result = markd_core_pdf::export_pdf(&request, &cancel, &|p| {
                if !cancelled() {
                    let _ = tx_progress.send(Msg::Progress(p));
                }
            });
            if cancelled() {
                let _ = tx.send(Msg::Done(Err("已取消导出".to_string())));
                ctx2.request_repaint();
                return;
            }
            let out = match result {
                Ok(res) => markd_core_pdf::write_result(&target, &res).map(|_| target.clone()),
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::Done(out));
            ctx2.request_repaint();
        });
    }

    /// 每帧回收进度与最终结果。返回 Some 表示一次导出刚刚完成（成功或失败）。
    pub(super) fn poll(&mut self, ctx: &egui::Context) -> Option<Result<PathBuf, String>> {
        if !self.busy {
            return None;
        }
        let now = Instant::now();
        if let Some(rx) = self.rx.take() {
            loop {
                match rx.try_recv() {
                    Ok(Msg::Progress(p)) => {
                        let ratio = p.ratio() * 100.0;
                        self.stage = p.stage;
                        self.actual = self.actual.max(ratio);
                    }
                    Ok(Msg::Done(result)) => {
                        self.ready = Some((now, result));
                        break;
                    }
                    Err(TryRecvError::Empty) => {
                        self.rx = Some(rx);
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        if self.ready.is_none() {
                            self.ready = Some((now, Err("导出线程意外退出".to_string())));
                        }
                        break;
                    }
                }
            }
        }

        if let Some((at, _)) = &self.ready {
            self.shown = (self.shown + 0.25).min(1.0);
            let finished = self.shown >= 0.995 && at.elapsed() >= Duration::from_millis(120);
            if finished {
                self.busy = false;
                self.started_at = None;
                let (_, result) = self.ready.take().unwrap();
                match &result {
                    Ok(p) => self.finished_path = Some(p.clone()),
                    Err(e) => self.error = Some(e.clone()),
                }
                return Some(result);
            }
            ctx.request_repaint_after(Duration::from_millis(16));
            return None;
        }

        // 后台按阶段回报实际进度；展示层做平滑缓动，避免百分比跳变。
        let target = (self.actual / 100.0).clamp(0.01, 0.94);
        if target > self.shown {
            self.shown = (self.shown + (target - self.shown) * 0.4 + 0.002).min(target);
        }
        ctx.request_repaint_after(Duration::from_millis(16));
        None
    }
}

impl MarkdApp {
    /// 自研 PDF 的阻塞弹窗是否正在显示（进度 / 失败提示）。
    pub(super) fn self_pdf_modal_active(&self) -> bool {
        self.self_pdf.is_busy() || self.self_pdf.error.is_some()
    }

    /// 点击工具页「自研PDF」：先打开设置弹窗；确认后在后台排版导出并显示阻塞进度卡片。
    pub(super) fn export_self_pdf(&mut self, ctx: &egui::Context) {
        if self.self_pdf.is_busy() || self.pdf.is_busy() {
            return;
        }
        self.self_pdf.open_dialog(&self.doc);
        ctx.request_repaint();
    }

    /// 确认自研 PDF 设置弹窗：校验路径、保存选项、启动后台导出。
    pub(super) fn confirm_self_pdf_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.self_pdf.dialog.take() else {
            return;
        };
        dialog.sync_margins_to_options();
        let raw = dialog.target.trim().to_string();
        if raw.is_empty() {
            dialog.error = "请填写导出路径".to_string();
            self.self_pdf.dialog = Some(dialog);
            return;
        }
        let raw = if let Some(rest) = raw.strip_prefix("~/") {
            match std::env::var_os("HOME") {
                Some(home) => PathBuf::from(home).join(rest).to_string_lossy().to_string(),
                None => raw,
            }
        } else {
            raw
        };
        let mut target = PathBuf::from(&raw);
        if target.extension().is_none() {
            target.set_extension("pdf");
        }
        if let Some(parent) = target.parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            dialog.error = format!("无法创建导出目录：{e}");
            self.self_pdf.dialog = Some(dialog);
            return;
        }
        // 免费版兜底：即使用户以前保存过「关闭水印」，非会员导出时仍强制带水印。
        if !self.membership_has("export.pdf") {
            dialog.options.watermark.enabled = true;
            let text = dialog.options.watermark.text.trim();
            if text.is_empty() || text == "Markd" {
                dialog.options.watermark.text = "Markd 免费版".to_string();
            }
        }
        self.self_pdf.save_dialog_options(&dialog.options);
        let title = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "未命名文档".to_string());
        let source = self.doc.source();
        let base_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let req = ExportRequest::from_markdown(
            &source,
            self.config.clone(),
            dialog.options,
            title,
            base_dir.as_deref(),
        );
        self.self_pdf.start(req, target, ctx);
    }

    /// 每帧在 `App::ui` 最末调用：画阻塞式进度卡片或失败提示。
    pub(super) fn show_self_pdf_overlay(&mut self, ctx: &egui::Context) {
        if self.self_pdf.is_busy() {
            self.show_self_pdf_progress(ctx);
        } else if self.self_pdf.error.is_some() {
            self.show_self_pdf_error(ctx);
        }
    }

    fn show_self_pdf_progress(&self, ctx: &egui::Context) {
        ctx.request_repaint_after(Duration::from_millis(16));
        let theme = &self.theme;
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let shown = self.self_pdf.progress();
        let pct = (shown * 100.0).round().clamp(0.0, 100.0) as i32;
        let file_line = short_name(self.self_pdf.file_name(), 36);
        let stage = self.self_pdf.stage().to_string();
        let card_w = 392.0_f32;
        let card_h = 80.0_f32;
        let _modal = egui::Modal::new(egui::Id::unique("markd_self_pdf_progress_modal"))
            .area(
                egui::Modal::default_area(egui::Id::unique("markd_self_pdf_progress_modal"))
                    .order(egui::Order::Tooltip),
            )
            .backdrop_color(self.pdf_modal_backdrop())
            .frame(self.pdf_modal_frame(egui::Margin {
                left: 24,
                right: 24,
                top: 22,
                bottom: 22,
            }))
            .show(ctx, |ui| {
                ui.set_width(card_w);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
                let left = rect.left();
                let right = rect.right();
                let p = ui.painter();
                let icon_rect =
                    egui::Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(26.0, 26.0));
                let icon_bg = Color32::from_rgba_unmultiplied(
                    theme.accent.r(),
                    theme.accent.g(),
                    theme.accent.b(),
                    if dark { 42 } else { 24 },
                );
                p.rect_filled(icon_rect, 8.0, icon_bg);
                let ink = theme.accent;
                let lx = icon_rect.left() + 8.0;
                let ly = icon_rect.top() + 6.0;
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
                    egui::pos2(left + 38.0, rect.top()),
                    egui::Align2::LEFT_TOP,
                    "正在导出 PDF · 自研引擎",
                    egui::FontId::proportional(15.0),
                    theme.text,
                );
                p.text(
                    egui::pos2(left + 38.0, rect.top() + 22.0),
                    egui::Align2::LEFT_TOP,
                    &file_line,
                    egui::FontId::proportional(11.5),
                    theme.dim,
                );
                let bar_label_y = rect.top() + 54.0;
                p.text(
                    egui::pos2(left, bar_label_y),
                    egui::Align2::LEFT_CENTER,
                    &stage,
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
                    egui::pos2(left, rect.top() + 68.0),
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
                    super::paint::paint_crisp_rounded_fill(p, fill, 3, theme.accent);
                    if fw > 9.0 {
                        p.circle_filled(
                            egui::pos2(fill.right() - 3.0, fill.center().y),
                            1.6,
                            Color32::WHITE,
                        );
                    }
                }
            });
    }

    fn show_self_pdf_error(&mut self, ctx: &egui::Context) {
        let theme = self.theme.clone();
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let message = self.self_pdf.error.clone().unwrap_or_default();
        let card_w = 392.0_f32;
        let card_h = 150.0_f32;
        let mut dismiss = false;
        let modal = egui::Modal::new(egui::Id::unique("markd_self_pdf_error_modal"))
            .area(
                egui::Modal::default_area(egui::Id::unique("markd_self_pdf_error_modal"))
                    .order(egui::Order::Tooltip),
            )
            .backdrop_color(self.pdf_modal_backdrop())
            .frame(self.pdf_modal_frame(egui::Margin {
                left: 24,
                right: 24,
                top: 22,
                bottom: 20,
            }))
            .show(ctx, |ui| {
                ui.set_width(card_w);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
                let left = rect.left();
                let right = rect.right();
                let p = ui.painter();
                let icon_c = egui::pos2(left + 18.0, rect.top() + 18.0);
                p.circle_filled(
                    icon_c,
                    18.0,
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        if dark { 48 } else { 30 },
                    ),
                );
                let bang = p.layout_no_wrap(
                    "!".to_owned(),
                    egui::FontId::proportional(18.0),
                    theme.accent,
                );
                p.galley(
                    egui::pos2(
                        icon_c.x - bang.size().x * 0.5,
                        icon_c.y - bang.size().y * 0.5,
                    ),
                    bang,
                    theme.accent,
                );
                p.text(
                    egui::pos2(left + 46.0, rect.top() + 18.0),
                    egui::Align2::LEFT_CENTER,
                    "自研 PDF 导出失败",
                    egui::FontId::proportional(15.5),
                    theme.text,
                );
                let body = p.layout(
                    message.clone(),
                    egui::FontId::proportional(12.5),
                    theme.text,
                    card_w,
                );
                p.galley(egui::pos2(left, rect.top() + 48.0), body, theme.text);
                let btn_w = 104.0;
                let btn_h = 34.0;
                let btn_rect = egui::Rect::from_min_size(
                    egui::pos2(right - btn_w, rect.bottom() - btn_h),
                    egui::vec2(btn_w, btn_h),
                );
                let resp = ui.interact(
                    btn_rect,
                    egui::Id::unique("markd_self_pdf_error_ok"),
                    egui::Sense::click(),
                );
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let r = if resp.hovered() {
                    btn_rect.translate(egui::vec2(0.0, -1.0))
                } else {
                    btn_rect
                };
                let accent2 = lighten(theme.accent, if dark { 34 } else { 42 });
                super::paint::paint_gradient_rounded(p, r, 10, theme.accent, accent2);
                let label = p.layout_no_wrap(
                    "知道了".to_owned(),
                    egui::FontId::proportional(12.5),
                    Color32::WHITE,
                );
                p.galley(
                    egui::pos2(
                        r.center().x - label.size().x * 0.5,
                        r.center().y - label.size().y * 0.5,
                    ),
                    label,
                    Color32::WHITE,
                );
                if resp.clicked() {
                    dismiss = true;
                }
            });
        if modal.should_close() || dismiss {
            self.self_pdf.error = None;
            ctx.request_repaint();
        }
    }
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

fn lighten(c: Color32, amount: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(amount),
        c.g().saturating_add(amount),
        c.b().saturating_add(amount),
    )
}

fn paper_label(paper: PaperSize) -> &'static str {
    match paper {
        PaperSize::A4 => "A4",
        PaperSize::A3 => "A3",
        PaperSize::A5 => "A5",
        PaperSize::Letter => "Letter",
        PaperSize::Legal => "Legal",
    }
}

fn self_pdf_section<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    dark: bool,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let bg = if dark {
        Color32::from_rgb(0x2b, 0x26, 0x3d)
    } else {
        Color32::from_rgb(0xf7, 0xf7, 0xfb)
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(egui::Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(
                theme.border.r(),
                theme.border.g(),
                theme.border.b(),
                130,
            ),
        ))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 11,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.0, theme.accent);
                ui.add_space(3.0);
                ui.label(RichText::new(title).strong().color(theme.text));
            });
            ui.add_space(7.0);
            add_contents(ui)
        })
        .inner
}

fn self_pdf_field(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    ui.label(RichText::new(text).small().color(theme.dim));
}

fn self_pdf_pill(
    ui: &mut egui::Ui,
    theme: &Theme,
    dark: bool,
    id: &str,
    label: &str,
    selected: bool,
) -> bool {
    let width = (label.chars().count() as f32 * 8.0 + 20.0).max(44.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::hover());
    let resp = ui.interact(
        rect,
        egui::Id::unique(format!("markd_self_pdf_pill_{id}_{label}")),
        egui::Sense::click(),
    );
    let p = ui.painter();
    if selected {
        p.rect_filled(
            rect,
            9.0,
            Color32::from_rgba_unmultiplied(
                theme.accent.r(),
                theme.accent.g(),
                theme.accent.b(),
                if dark { 70 } else { 42 },
            ),
        );
        p.rect_stroke(
            rect,
            9.0,
            egui::Stroke::new(1.0, theme.accent),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_filled(
            rect,
            9.0,
            Color32::from_rgba_unmultiplied(
                theme.accent.r(),
                theme.accent.g(),
                theme.accent.b(),
                if dark { 18 } else { 10 },
            ),
        );
        p.rect_stroke(
            rect,
            9.0,
            egui::Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if selected { theme.accent } else { theme.dim };
    let galley = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(11.5), ink);
    p.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        ink,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn self_pdf_button(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    dark: bool,
    label: &str,
    primary: bool,
) -> bool {
    let width = if label.chars().count() > 5 {
        104.0
    } else {
        82.0
    };
    let height = 34.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let resp = ui.interact(
        rect,
        egui::Id::unique(format!("markd_self_pdf_btn_{label}")),
        egui::Sense::click(),
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let r = if resp.hovered() {
        rect.translate(egui::vec2(0.0, -1.0))
    } else {
        rect
    };
    if primary {
        let accent2 = lighten(theme.accent, if dark { 34 } else { 42 });
        super::paint::paint_gradient_rounded(p, r, 10, theme.accent, accent2);
    } else {
        let bg = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else {
            Color32::from_rgba_unmultiplied(
                theme.accent.r(),
                theme.accent.g(),
                theme.accent.b(),
                14,
            )
        };
        p.rect_filled(r, 10.0, bg);
        p.rect_stroke(
            r,
            10.0,
            egui::Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if primary { Color32::WHITE } else { theme.text };
    let galley = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.5), ink);
    p.galley(
        egui::pos2(
            r.center().x - galley.size().x * 0.5,
            r.center().y - galley.size().y * 0.5,
        ),
        galley,
        ink,
    );
    resp.clicked()
}

impl MarkdApp {
    /// 工具页「自研PDF」导出设置弹窗：页面、页边距、页眉页脚、背景水印与文档属性。
    pub(super) fn self_pdf_dialog_window(&mut self, ctx: &egui::Context) {
        if !self.self_pdf.dialog_open() {
            return;
        }
        let theme = self.theme.clone();
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let frame = self.pdf_modal_frame(egui::Margin {
            left: 22,
            right: 22,
            top: 18,
            bottom: 18,
        });
        let backdrop = self.pdf_modal_backdrop();
        let screen = ctx.content_rect();
        let mut confirm = false;
        let mut cancel = false;
        let mut browse = false;
        let mut want_upgrade = false;
        // 会员权益 `export.pdf`：仅会员可关闭 / 自定义 PDF 水印。
        let pro_pdf = self.membership_has("export.pdf");
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        egui::Area::new(egui::Id::unique("markd_self_pdf_dialog_backdrop"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Middle)
            .interactable(true)
            .sense(egui::Sense::click())
            .show(ctx, |ui| {
                let screen_rect = ctx.content_rect();
                ui.painter().rect_filled(screen_rect, 0.0, backdrop);
                let resp = ui.interact(
                    screen_rect,
                    egui::Id::unique("markd_self_pdf_dialog_backdrop_click"),
                    egui::Sense::click(),
                );
                if resp.clicked() {
                    cancel = true;
                }
            });
        let mut open = true;
        egui::Window::new("自研 PDF 导出")
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(760.0)
            .constrain(true)
            .frame(frame)
            .show(ctx, |ui| {
                let p = ui.painter();
                let hdr_y = ui.cursor().top();
                let icon_rect = egui::Rect::from_min_size(
                    egui::pos2(ui.min_rect().left(), hdr_y),
                    egui::vec2(30.0, 30.0),
                );
                p.rect_filled(
                    icon_rect,
                    9.0,
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        if dark { 46 } else { 28 },
                    ),
                );
                let lx = icon_rect.left() + 9.0;
                let ly = icon_rect.top() + 7.0;
                p.rect_stroke(
                    egui::Rect::from_min_size(egui::pos2(lx, ly), egui::vec2(12.0, 16.0)),
                    2.0,
                    egui::Stroke::new(1.4, theme.accent),
                    egui::StrokeKind::Inside,
                );
                for k in 0..3 {
                    let y = ly + 4.0 + k as f32 * 3.4;
                    p.line_segment(
                        [egui::pos2(lx + 3.0, y), egui::pos2(lx + 9.0, y)],
                        egui::Stroke::new(1.1, theme.accent),
                    );
                }
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 1.0),
                    egui::Align2::LEFT_TOP,
                    "自研 PDF 导出",
                    egui::FontId::proportional(16.0),
                    theme.text,
                );
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 19.0),
                    egui::Align2::LEFT_TOP,
                    "按编辑区样式原样排版，可配置页面、页眉页脚与背景水印",
                    egui::FontId::proportional(11.5),
                    theme.dim,
                );
                ui.add_space(40.0);

                let max_h = (screen.height() - 200.0).clamp(280.0, 560.0);
                egui::ScrollArea::vertical()
                    .max_height(max_h)
                    .show(ui, |ui| {
                        let Some(d) = self.self_pdf.dialog.as_mut() else {
                            return;
                        };
                        ui.columns(2, |columns| {
                            {
                                let ui = &mut columns[0];
                                ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 6.0);
                                self_pdf_section(ui, &theme, dark, "导出位置", |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut d.target)
                                                .hint_text("输入完整路径，如 ~/Documents/报告.pdf")
                                                .desired_width(ui.available_width() - 66.0),
                                        );
                                        if ui.button("浏览…").clicked() {
                                            browse = true;
                                        }
                                    });
                                    if !d.error.is_empty() {
                                        ui.add_space(3.0);
                                        ui.label(
                                            RichText::new(d.error.clone())
                                                .small()
                                                .color(theme.accent),
                                        );
                                    }
                                });
                                ui.add_space(8.0);
                                self_pdf_section(ui, &theme, dark, "页面", |ui| {
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "纸张");
                                        egui::ComboBox::from_id_salt("markd_self_pdf_paper")
                                            .selected_text(paper_label(d.options.paper))
                                            .width(90.0)
                                            .show_ui(ui, |ui| {
                                                for paper in [
                                                    PaperSize::A4,
                                                    PaperSize::A3,
                                                    PaperSize::A5,
                                                    PaperSize::Letter,
                                                    PaperSize::Legal,
                                                ] {
                                                    if ui
                                                        .selectable_label(
                                                            d.options.paper == paper,
                                                            paper_label(paper),
                                                        )
                                                        .clicked()
                                                    {
                                                        d.options.paper = paper;
                                                    }
                                                }
                                            });
                                        ui.add_space(12.0);
                                        self_pdf_field(ui, &theme, "方向");
                                        if self_pdf_pill(
                                            ui,
                                            &theme,
                                            dark,
                                            "portrait",
                                            "纵向",
                                            d.options.orientation
                                                == markd_core_pdf::config::Orientation::Portrait,
                                        ) {
                                            d.options.orientation =
                                                markd_core_pdf::config::Orientation::Portrait;
                                        }
                                        ui.add_space(3.0);
                                        if self_pdf_pill(
                                            ui,
                                            &theme,
                                            dark,
                                            "landscape",
                                            "横向",
                                            d.options.orientation
                                                == markd_core_pdf::config::Orientation::Landscape,
                                        ) {
                                            d.options.orientation =
                                                markd_core_pdf::config::Orientation::Landscape;
                                        }
                                    });
                                });
                                ui.add_space(8.0);
                                self_pdf_section(ui, &theme, dark, "页边距（毫米）", |ui| {
                                    ui.horizontal(|ui| {
                                        for (label, value) in [
                                            ("上", &mut d.margin_top_mm),
                                            ("下", &mut d.margin_bottom_mm),
                                        ] {
                                            self_pdf_field(ui, &theme, label);
                                            ui.add(
                                                egui::DragValue::new(value)
                                                    .range(0.0..=60.0)
                                                    .speed(0.5)
                                                    .suffix(" mm")
                                                    .fixed_decimals(0),
                                            );
                                            ui.add_space(8.0);
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (label, value) in [
                                            ("左", &mut d.margin_left_mm),
                                            ("右", &mut d.margin_right_mm),
                                        ] {
                                            self_pdf_field(ui, &theme, label);
                                            ui.add(
                                                egui::DragValue::new(value)
                                                    .range(0.0..=60.0)
                                                    .speed(0.5)
                                                    .suffix(" mm")
                                                    .fixed_decimals(0),
                                            );
                                            ui.add_space(8.0);
                                        }
                                    });
                                });
                                ui.add_space(8.0);
                                self_pdf_section(ui, &theme, dark, "页面外观", |ui| {
                                    ui.checkbox(
                                        &mut d.options.background,
                                        "使用主题背景（所见即所得）",
                                    );
                                    ui.add_space(2.0);
                                    ui.checkbox(&mut d.options.page_numbers, "页脚显示页码");
                                });
                            }
                            {
                                let ui = &mut columns[1];
                                ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 6.0);
                                self_pdf_section(ui, &theme, dark, "页眉与页脚", |ui| {
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "页眉");
                                        let mut text = d.options.header.clone().unwrap_or_default();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut text)
                                                    .hint_text("{title} · {page} / {total}")
                                                    .desired_width(ui.available_width()),
                                            )
                                            .changed()
                                        {
                                            d.options.header = if text.trim().is_empty() {
                                                None
                                            } else {
                                                Some(text)
                                            };
                                        }
                                    });
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "页脚");
                                        let mut text = d.options.footer.clone().unwrap_or_default();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut text)
                                                    .hint_text("Markd · 第 {page} / {total} 页")
                                                    .desired_width(ui.available_width()),
                                            )
                                            .changed()
                                        {
                                            d.options.footer = if text.trim().is_empty() {
                                                None
                                            } else {
                                                Some(text)
                                            };
                                        }
                                    });
                                    ui.label(
                                        RichText::new(
                                            "占位符：{title} 标题 · {page} 当前页 · {total} 总页数",
                                        )
                                        .small()
                                        .color(theme.dim),
                                    );
                                });
                                ui.add_space(8.0);
                                self_pdf_section(ui, &theme, dark, "背景水印", |ui| {
                                    if !pro_pdf {
                                        // 非会员：强制启用水印并锁定水印设置（免费版 Watermark）。
                                        d.options.watermark.enabled = true;
                                        let text = d.options.watermark.text.trim();
                                        if text.is_empty() || text == "Markd" {
                                            d.options.watermark.text = "Markd 免费版".to_string();
                                        }
                                        egui::Frame::new()
                                            .fill(Color32::from_rgba_unmultiplied(
                                                theme.accent.r(),
                                                theme.accent.g(),
                                                theme.accent.b(),
                                                if dark { 34 } else { 18 },
                                            ))
                                            .corner_radius(egui::CornerRadius::same(7))
                                            .inner_margin(egui::Margin::symmetric(9, 7))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(
                                                            "免费版导出 PDF 固定带水印；开通会员后可自定义或关闭水印。",
                                                        )
                                                        .small()
                                                        .color(theme.text),
                                                    );
                                                    if ui.link("开通会员").clicked() {
                                                        want_upgrade = true;
                                                    }
                                                });
                                            });
                                        ui.add_space(2.0);
                                    }
                                    ui.add_enabled_ui(pro_pdf, |ui| {
                                    ui.checkbox(&mut d.options.watermark.enabled, "启用背景水印");
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "文字");
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut d.options.watermark.text,
                                            )
                                            .hint_text("如：内部资料 / Markd")
                                            .desired_width(ui.available_width()),
                                        );
                                    });
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "不透明度");
                                        let mut pct = (d.options.watermark.opacity * 100.0).round();
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut pct)
                                                    .range(1.0..=60.0)
                                                    .speed(1.0)
                                                    .suffix(" %")
                                                    .fixed_decimals(0),
                                            )
                                            .changed()
                                        {
                                            d.options.watermark.opacity =
                                                (pct / 100.0).clamp(0.01, 0.60);
                                        }
                                        ui.add_space(10.0);
                                        self_pdf_field(ui, &theme, "角度");
                                        ui.add(
                                            egui::DragValue::new(
                                                &mut d.options.watermark.angle_deg,
                                            )
                                            .range(-90.0..=90.0)
                                            .speed(1.0)
                                            .suffix(" °")
                                            .fixed_decimals(0),
                                        );
                                    });
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "字号");
                                        ui.add(
                                            egui::DragValue::new(
                                                &mut d.options.watermark.font_size_pt,
                                            )
                                            .range(12.0..=160.0)
                                            .speed(1.0)
                                            .suffix(" pt")
                                            .fixed_decimals(0),
                                        );
                                    });
                                    });
                                });
                                ui.add_space(8.0);
                                self_pdf_section(ui, &theme, dark, "文档信息", |ui| {
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "标题");
                                        let mut text = d.options.title.clone().unwrap_or_default();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut text)
                                                    .hint_text("留空则使用文档标题")
                                                    .desired_width(ui.available_width()),
                                            )
                                            .changed()
                                        {
                                            d.options.title = if text.trim().is_empty() {
                                                None
                                            } else {
                                                Some(text)
                                            };
                                        }
                                    });
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        self_pdf_field(ui, &theme, "作者");
                                        let mut text = d.options.author.clone().unwrap_or_default();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut text)
                                                    .hint_text("可选")
                                                    .desired_width(ui.available_width()),
                                            )
                                            .changed()
                                        {
                                            d.options.author = if text.trim().is_empty() {
                                                None
                                            } else {
                                                Some(text)
                                            };
                                        }
                                    });
                                });
                            }
                        });
                    });
                ui.add_space(12.0);
                let line_y = ui.cursor().top();
                ui.painter().hline(
                    ui.min_rect().left()..=ui.min_rect().right(),
                    line_y,
                    egui::Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(
                            theme.border.r(),
                            theme.border.g(),
                            theme.border.b(),
                            160,
                        ),
                    ),
                );
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self_pdf_button(ui, ctx, &theme, dark, "开始导出", true) {
                        confirm = true;
                    }
                    ui.add_space(8.0);
                    if self_pdf_button(ui, ctx, &theme, dark, "取消", false) {
                        cancel = true;
                    }
                });
            });
        if browse {
            let current = self
                .self_pdf
                .dialog
                .as_ref()
                .map(|d| d.target.clone())
                .unwrap_or_default();
            let file_name = PathBuf::from(&current)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "document.pdf".to_string());
            if let Some(path) = rfd::FileDialog::new()
                .set_title("选择自研 PDF 保存位置")
                .set_file_name(&file_name)
                .add_filter("PDF 文档", &["pdf"])
                .save_file()
                && let Some(d) = self.self_pdf.dialog.as_mut()
            {
                d.target = path.to_string_lossy().to_string();
                d.error.clear();
            }
        }
        if want_upgrade {
            self.ensure_feature(ctx, "export.pdf", "PDF 无水印导出");
        }
        if cancel || !open {
            self.self_pdf.dialog = None;
        } else if confirm {
            self.self_pdf.dialog.as_mut().map(|d| d.error.clear());
            self.confirm_self_pdf_dialog(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_export_writes_pdf_and_reports_completion() {
        let dir = std::env::temp_dir().join(format!("markd-self-pdf-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("out.pdf");
        let _ = std::fs::remove_file(&target);
        let ctx = egui::Context::default();
        let req = ExportRequest::from_markdown(
            "# 标题\n\n正文 **加粗** 与 `代码`\n",
            Config::default(),
            SelfPdfOptions::default(),
            "自测",
            None,
        );
        let mut job = SelfPdfExport::new();
        job.start(req, target.clone(), &ctx);
        assert!(job.is_busy(), "启动后应处于阻塞导出态");
        let start = Instant::now();
        let mut done = None;
        while done.is_none() && start.elapsed() < Duration::from_secs(60) {
            done = job.poll(&ctx);
            if done.is_none() {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let result = done.expect("导出应在超时前完成");
        assert!(result.is_ok(), "导出失败：{result:?}");
        assert!(!job.is_busy());
        let bytes = std::fs::read(&target).expect("应写出 PDF 文件");
        assert!(bytes.starts_with(b"%PDF"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
