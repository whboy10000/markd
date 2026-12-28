//! 自研 PDF 引擎的异步调度与界面层。
//!
//! 与浏览器打印（`pdf_export.rs`）完全独立：
//! 1. 点击「自研PDF」→ 主线程用 rfd 选保存路径；
//! 2. 后台线程跑 `markd-core-pdf` 五层管线，边跑边回传阶段/百分比；
//! 3. 窗口居中显示阻塞式进度卡片，完成或失败才解除阻塞。

use super::*;
use markd_core_pdf::config::{ExportProgress, SelfPdfOptions};
use markd_core_pdf::ExportRequest;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

enum Msg {
    Progress(ExportProgress),
    Done(Result<PathBuf, String>),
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
        }
    }

    pub(super) fn is_busy(&self) -> bool {
        self.busy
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
            let cancelled = || token.load(Ordering::SeqCst) != generation_id || cancel.load(Ordering::SeqCst);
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

    /// 点击工具页「自研PDF」：主线程选路径 → 后台排版导出 → 阻塞进度卡片。
    pub(super) fn export_self_pdf(&mut self, ctx: &egui::Context) {
        if self.self_pdf.is_busy() || self.pdf.is_busy() {
            return;
        }
        let title = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "未命名文档".to_string());
        let source = self.doc.source();
        let default_name = format!("{}.pdf", title.replace(['/', '\\', ':'], "_"));
        // rfd 必须在主线程调用（文档要求：主线程外调 rfd 是禁止项）。
        let Some(target) = rfd::FileDialog::new()
            .set_title("导出为 PDF（自研引擎）")
            .set_file_name(&default_name)
            .add_filter("PDF 文档", &["pdf"])
            .save_file()
        else {
            return;
        };
        let base_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let options = SelfPdfOptions::default();
        let req = ExportRequest::from_markdown(
            &source,
            self.config.clone(),
            options,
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
            .area(egui::Modal::default_area(egui::Id::unique(
                "markd_self_pdf_progress_modal",
            ))
            .order(egui::Order::Tooltip))
            .backdrop_color(self.pdf_modal_backdrop())
            .frame(self.pdf_modal_frame(egui::Margin {
                left: 24,
                right: 24,
                top: 22,
                bottom: 22,
            }))
            .show(ctx, |ui| {
                ui.set_width(card_w);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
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
            .area(egui::Modal::default_area(egui::Id::unique(
                "markd_self_pdf_error_modal",
            ))
            .order(egui::Order::Tooltip))
            .backdrop_color(self.pdf_modal_backdrop())
            .frame(self.pdf_modal_frame(egui::Margin {
                left: 24,
                right: 24,
                top: 22,
                bottom: 20,
            }))
            .show(ctx, |ui| {
                ui.set_width(card_w);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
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
                let bang = p.layout_no_wrap("!".to_owned(), egui::FontId::proportional(18.0), theme.accent);
                p.galley(
                    egui::pos2(icon_c.x - bang.size().x * 0.5, icon_c.y - bang.size().y * 0.5),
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
                let body = p.layout(message.clone(), egui::FontId::proportional(12.5), theme.text, card_w);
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
                let label = p.layout_no_wrap("知道了".to_owned(), egui::FontId::proportional(12.5), Color32::WHITE);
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
