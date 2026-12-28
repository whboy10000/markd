//! Typst 一键安装的异步调度层，与 `pandoc_export` 共用两条不变量：
//! 1. 后台线程每有进展/结束都 `request_repaint()`，egui 才会来收消息；
//! 2. 代际号单调递增，旧任务发现过期即自行放弃，不会把旧路径写进配置。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub(super) enum InstallEvent {
    /// 阶段文案 + 0..=1 进度（大小未知时为 0）。
    Progress {
        text: String,
        ratio: f32,
    },
    /// 安装并复验成功，回传可执行文件的绝对路径。
    Done(PathBuf),
    Failed(String),
}

pub(super) struct PdfEngineInstall {
    generation: Arc<AtomicU64>,
    rx: Option<Receiver<(u64, InstallEvent)>>,
    busy: bool,
}

impl PdfEngineInstall {
    pub(super) fn new() -> Self {
        Self {
            generation: Arc::new(AtomicU64::new(0)),
            rx: None,
            busy: false,
        }
    }

    pub(super) fn is_busy(&self) -> bool {
        self.busy
    }

    /// 取消当前安装：递增代际号即可，后台线程会在下一个检查点退出。
    pub(super) fn cancel(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.busy = false;
        self.rx = None;
    }

    pub(super) fn start(&mut self, ctx: &egui::Context) {
        self.cancel();
        let generation_id = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;

        let token = Arc::clone(&self.generation);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let cancelled = || token.load(Ordering::SeqCst) != generation_id;
            let tx_progress = |text: String, ratio: f32| {
                if !cancelled() {
                    let _ = tx.send((generation_id, InstallEvent::Progress { text, ratio }));
                    ctx2.request_repaint();
                }
            };
            let mut last_report: Option<Instant> = None;
            let result = crate::engine::install_typst(
                |p| {
                    use crate::engine::InstallProgress;
                    match p {
                        InstallProgress::Downloading { url, done, total } => {
                            let ratio = if total > 0 {
                                (done as f32 / total as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            // 按 0.1s 节流：后台可能高频回调，UI 只需最新值。
                            let should_send = match last_report {
                                None => true,
                                Some(at) if at.elapsed() >= Duration::from_millis(100) => true,
                                _ => false,
                            };
                            if should_send {
                                last_report = Some(Instant::now());
                            }
                            if should_send {
                                let mb = done as f64 / (1024.0 * 1024.0);
                                let total_mb = total as f64 / (1024.0 * 1024.0);
                                let source = if url.contains("github.com") {
                                    "官方源"
                                } else {
                                    "备用镜像"
                                };
                                tx_progress(
                                    format!(
                                        "正在从{source}下载 Typst {:.1} / {:.1} MB…",
                                        mb, total_mb
                                    ),
                                    ratio,
                                );
                            }
                        }
                        InstallProgress::Verifying => {
                            tx_progress("正在校验 SHA-256…".to_string(), 1.0);
                        }
                        InstallProgress::Extracting => {
                            tx_progress("正在解压到用户目录…".to_string(), 1.0);
                        }
                        InstallProgress::Checking => {
                            tx_progress("正在验证 Typst 能否运行…".to_string(), 1.0);
                        }
                    }
                },
                cancelled,
            );
            if cancelled() {
                return;
            }
            let event = match result {
                Ok(path) => InstallEvent::Done(path),
                Err(e) if e == crate::engine::INSTALL_CANCELLED => return,
                Err(e) => InstallEvent::Failed(e),
            };
            let _ = tx.send((generation_id, event));
            ctx2.request_repaint();
        });
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) -> Option<InstallEvent> {
        let rx = self.rx.take()?;
        match rx.try_recv() {
            Ok((generation_id, event)) => {
                if generation_id != self.generation.load(Ordering::SeqCst) {
                    return None;
                }
                if matches!(event, InstallEvent::Done(_) | InstallEvent::Failed(_)) {
                    self.busy = false;
                }
                Some(event)
            }
            Err(TryRecvError::Empty) => {
                self.rx = Some(rx);
                ctx.request_repaint_after(Duration::from_millis(150));
                None
            }
            Err(TryRecvError::Disconnected) => {
                self.busy = false;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_invalidates_in_flight_job() {
        let mut job = PdfEngineInstall::new();
        job.start(&egui::Context::default());
        assert!(job.is_busy());
        job.cancel();
        assert!(!job.is_busy());
    }
}
