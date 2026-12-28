//! PDF 导出的异步调度层，与 `pandoc_export` 同一套不变量：
//! 1. 后台线程完成后必须 `request_repaint()`，否则 egui 不会主动跑下一帧；
//! 2. 连续触发时旧任务靠代际号作废，迟到的结果不能覆盖新任务。
//!
//! 导出期间界面显示窗口居中的阻塞式进度卡片（盖住全部面板并拦截输入），
//! 本机没有可用浏览器时则弹出提示，告知需要安装谷歌浏览器或 IE 浏览器。

use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

type Outcome = Result<PathBuf, String>;

pub(super) struct PdfExport {
    generation: Arc<AtomicU64>,
    rx: Option<Receiver<(u64, Outcome)>>,
    busy: bool,
    /// 进度卡片上展示的目标文件名。
    file_name: String,
    started_at: Option<Instant>,
    /// 平滑后的显示进度 0.0..=1.0。
    shown: f32,
    /// 后台结果先收下，等进度条平滑走到 100% 再交给调用方收尾。
    ready: Option<(Instant, Outcome)>,
}

impl PdfExport {
    pub(super) fn new() -> Self {
        Self {
            generation: Arc::new(AtomicU64::new(0)),
            rx: None,
            busy: false,
            file_name: String::new(),
            started_at: None,
            shown: 0.0,
            ready: None,
        }
    }

    pub(super) fn is_busy(&self) -> bool {
        self.busy
    }

    pub(super) fn file_name(&self) -> &str {
        &self.file_name
    }

    pub(super) fn progress(&self) -> f32 {
        self.shown.clamp(0.0, 1.0)
    }

    pub(super) fn start(&mut self, request: crate::pdf::PdfRequest, ctx: &egui::Context) {
        let generation_id = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.file_name = request
            .target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "document.pdf".to_string());
        self.started_at = Some(Instant::now());
        self.shown = 0.0;
        self.ready = None;

        let token = Arc::clone(&self.generation);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let cancelled = || token.load(Ordering::SeqCst) != generation_id;
            let result = crate::pdf::convert(request, cancelled);
            if cancelled() {
                return;
            }
            let _ = tx.send((generation_id, result));
            ctx2.request_repaint();
        });
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) -> Option<Outcome> {
        if !self.busy {
            return None;
        }
        let now = Instant::now();
        if self.ready.is_none() {
            let Some(rx) = self.rx.take() else {
                self.busy = false;
                self.started_at = None;
                return None;
            };
            match rx.try_recv() {
                Ok((generation_id, result)) => {
                    if generation_id == self.generation.load(Ordering::SeqCst) {
                        self.ready = Some((now, result));
                    } else {
                        // 迟到的旧任务结果：直接作废，不覆盖新任务。
                        self.busy = false;
                        self.started_at = None;
                        return None;
                    }
                }
                Err(TryRecvError::Empty) => {
                    self.rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.busy = false;
                    self.started_at = None;
                    return None;
                }
            }
        }

        if self.ready.is_some() {
            // 结果已到：快速补满进度条，停留一小会儿让用户看清「完成了」再收起。
            self.shown = (self.shown + 0.28).min(1.0);
            let finished = self.shown >= 0.995
                && self
                    .ready
                    .as_ref()
                    .is_some_and(|(at, _)| at.elapsed() >= Duration::from_millis(120));
            if finished {
                self.busy = false;
                self.started_at = None;
                return self.ready.take().map(|(_, result)| result);
            }
            ctx.request_repaint_after(Duration::from_millis(16));
            return None;
        }

        // 浏览器无头打印没有进度回调：按已用时间平滑推进到 92%，完成后再补满。
        let elapsed = self
            .started_at
            .map(|t| now.duration_since(t).as_secs_f32())
            .unwrap_or(0.0);
        let ramp = (elapsed / 0.45).min(1.0) * 0.08;
        let target = (0.92 * (1.0 - (-elapsed / 1.5).exp()))
            .max(ramp)
            .min(0.94);
        if target > self.shown {
            self.shown = (self.shown + (target - self.shown) * 0.4 + 0.001).min(target);
        }
        ctx.request_repaint_after(Duration::from_millis(16));
        None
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

impl MarkdApp {
    /// 导出进度 / 缺少浏览器提示是否正在阻塞主窗口。
    pub(super) fn pdf_modal_active(&self) -> bool {
        self.pdf.is_busy() || self.pdf_browser_prompt
    }

    /// 每帧在 `App::ui` 最末调用：把导出进度卡片或缺少浏览器提示盖在最上层。
    pub(super) fn show_pdf_export_overlay(&mut self, ctx: &egui::Context) {
        if self.pdf.is_busy() {
            self.show_pdf_export_progress(ctx);
        } else if self.pdf_browser_prompt {
            self.show_pdf_browser_prompt(ctx);
        }
    }

    pub(super) fn pdf_modal_frame(&self, inner: egui::Margin) -> egui::Frame {
        let dark = matches!(self.theme.kind, ThemeKind::Dark);
        let card_bg = if dark {
            Color32::from_rgb(0x23, 0x1e, 0x33)
        } else {
            Color32::from_rgb(0xff, 0xff, 0xff)
        };
        egui::Frame::new()
            .fill(card_bg)
            .stroke(egui::Stroke::new(1.0, self.theme.border))
            .corner_radius(egui::CornerRadius::same(18))
            .inner_margin(inner)
            .shadow(egui::epaint::Shadow {
                offset: [0, 20],
                blur: 52,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 160)
                } else {
                    Color32::from_rgba_unmultiplied(30, 40, 100, 70)
                },
            })
    }

    pub(super) fn pdf_modal_backdrop(&self) -> Color32 {
        if matches!(self.theme.kind, ThemeKind::Dark) {
            Color32::from_rgba_unmultiplied(5, 4, 12, 150)
        } else {
            Color32::from_rgba_unmultiplied(28, 22, 48, 62)
        }
    }

    /// 窗口居中的阻塞式导出进度卡片：圆角卡片 + 百分比 + 进度条。
    /// 不提供关闭 / 取消按钮，导出完成前主窗口保持阻塞。
    fn show_pdf_export_progress(&self, ctx: &egui::Context) {
        ctx.request_repaint_after(Duration::from_millis(16));
        let screen = ctx.content_rect();
        if !screen.is_positive() {
            return;
        }
        let theme = &self.theme;
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let shown = self.pdf.progress();
        let pct = (shown * 100.0).round().clamp(0.0, 100.0) as i32;
        let file_line = short_name(self.pdf.file_name(), 36);
        let card_w = 392.0_f32;
        let card_h = 80.0_f32;
        let modal = egui::Modal::new(egui::Id::unique("markd_pdf_export_progress_modal"))
            .area(egui::Modal::default_area(egui::Id::unique(
                "markd_pdf_export_progress_modal",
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
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(card_w, card_h),
                    egui::Sense::hover(),
                );
                let left = rect.left();
                let right = rect.right();
                let p = ui.painter();
                // 左上角小文档图标：一张带折角的淡色纸片（与加载进度卡片同款）。
                let icon_rect = egui::Rect::from_min_size(
                    egui::pos2(left, rect.top()),
                    egui::vec2(26.0, 26.0),
                );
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
                    "正在导出 PDF",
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
                    "正在生成 PDF 文件，请稍候…",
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
                    let fill =
                        egui::Rect::from_min_size(track.min, egui::vec2(fw, track.height()));
                    super::paint::paint_crisp_rounded_fill(p, fill, 3, theme.accent);
                    let head_x = fill.right() - 3.0;
                    if fw > 9.0 {
                        p.circle_filled(egui::pos2(head_x, fill.center().y), 1.6, Color32::WHITE);
                    }
                }
            });
        // 导出期间是阻塞态：不响应遮罩点击 / Esc / Enter 关闭。
        let _ = modal;
    }

    /// 本机未安装可用浏览器时的居中提示弹窗。
    fn show_pdf_browser_prompt(&mut self, ctx: &egui::Context) {
        let theme = self.theme.clone();
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let card_w = 392.0_f32;
        let card_h = 172.0_f32;
        let mut dismiss = false;

        let modal = egui::Modal::new(egui::Id::unique("markd_pdf_browser_prompt_modal"))
            .area(egui::Modal::default_area(egui::Id::unique(
                "markd_pdf_browser_prompt_modal",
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
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(card_w, card_h),
                    egui::Sense::hover(),
                );
                let left = rect.left();
                let right = rect.right();
                let p = ui.painter();

                // 头部：柔和主题色警示圆 + 标题。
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
                    egui::pos2(icon_c.x - bang.size().x * 0.5, icon_c.y - bang.size().y * 0.5),
                    bang,
                    theme.accent,
                );
                p.text(
                    egui::pos2(left + 46.0, rect.top() + 18.0),
                    egui::Align2::LEFT_CENTER,
                    "无法导出 PDF",
                    egui::FontId::proportional(15.5),
                    theme.text,
                );

                // 主提示：明确告知需要安装谷歌浏览器或 IE 浏览器才可使用。
                let main_y = rect.top() + 48.0;
                let main = p.layout(
                    crate::pdf::MISSING_BROWSER_MESSAGE.to_string(),
                    egui::FontId::proportional(12.5),
                    theme.text,
                    card_w,
                );
                let main_h = main.size().y;
                p.galley(egui::pos2(left, main_y), main, theme.text);

                let sub_y = main_y + main_h + 8.0;
                let sub = p.layout(
                    "安装完成后请重新点击「导出 PDF」，或在「偏好设置 → 导出」中指定浏览器路径。"
                        .to_string(),
                    egui::FontId::proportional(11.5),
                    theme.dim,
                    card_w,
                );
                p.galley(egui::pos2(left, sub_y), sub, theme.dim);

                // 底部右侧确认按钮。
                let btn_w = 104.0;
                let btn_h = 34.0;
                let btn_rect = egui::Rect::from_min_size(
                    egui::pos2(right - btn_w, rect.bottom() - btn_h),
                    egui::vec2(btn_w, btn_h),
                );
                let resp = ui.interact(
                    btn_rect,
                    egui::Id::unique("markd_pdf_browser_prompt_ok"),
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
                super::paint::paint_gradient_rounded(
                    p,
                    r,
                    10,
                    theme.accent,
                    accent2,
                );
                let label = p.layout_no_wrap(
                    "知道了".to_owned(),
                    egui::FontId::proportional(12.5),
                    Color32::WHITE,
                );
                p.galley(
                    egui::pos2(r.center().x - label.size().x * 0.5, r.center().y - label.size().y * 0.5),
                    label,
                    Color32::WHITE,
                );
                if resp.clicked() {
                    dismiss = true;
                }
            });

        if modal.should_close() || dismiss {
            self.pdf_browser_prompt = false;
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_ignores_stale_generation() {
        let mut job = PdfExport::new();
        let ctx = egui::Context::default();
        job.busy = true;
        job.started_at = Some(Instant::now());
        job.generation.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        tx.send((0, Ok(PathBuf::from("stale.pdf")))).unwrap();
        job.rx = Some(rx);
        assert!(job.poll(&ctx).is_none());
        assert!(!job.is_busy());
    }

    #[test]
    fn poll_accepts_current_generation_after_progress_completes() {
        let mut job = PdfExport::new();
        let ctx = egui::Context::default();
        job.busy = true;
        job.started_at = Some(Instant::now());
        job.generation.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        tx.send((1, Ok(PathBuf::from("fresh.pdf")))).unwrap();
        job.rx = Some(rx);
        let start = Instant::now();
        let mut out = None;
        while out.is_none() && start.elapsed() < Duration::from_secs(2) {
            out = job.poll(&ctx);
            if out.is_none() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        match out {
            Some(Ok(p)) => assert_eq!(p, PathBuf::from("fresh.pdf")),
            other => panic!("当前代际的结果应当被采纳：{other:?}"),
        }
        assert!(!job.is_busy());
        assert!(job.progress() >= 0.995);
    }

    #[test]
    fn progress_is_reported_before_result_ready() {
        let mut job = PdfExport::new();
        let ctx = egui::Context::default();
        job.busy = true;
        job.started_at = Some(Instant::now() - Duration::from_millis(600));
        job.generation.fetch_add(1, Ordering::SeqCst);
        let (_tx, rx) = mpsc::channel::<(u64, Outcome)>();
        job.rx = Some(rx);
        assert!(job.poll(&ctx).is_none());
        assert!(job.progress() > 0.0, "导出期间应显示正在推进的进度值");
        assert!(job.progress() < 1.0);
    }
}