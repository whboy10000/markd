//! 后台识别服务：应用启动时预热一次；模型缺失时按需下载；单 session 串行推理。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use super::OcrError;
use super::download::{self, DownloadProgress};
use super::infer::Recognizer;

pub enum EngineCommand {
    EnsureReady,
    Recognize { request_id: u64, tensor: Vec<f32> },
    DeleteModel,
}

pub enum EngineEvent {
    Progress(DownloadProgress),
    Ready,
    Result {
        request_id: u64,
        latex: String,
        elapsed_ms: u64,
    },
    Error {
        request_id: Option<u64>,
        message: String,
        cancelled: bool,
    },
    ModelDeleted {
        freed: u64,
    },
}

/// 主线程持有的服务句柄。
pub struct EngineHandle {
    tx: Sender<EngineCommand>,
    pub events: Receiver<EngineEvent>,
    cancel: std::sync::Arc<AtomicBool>,
    /// 后台是否正在下载/加载（避免重复发送 EnsureReady）。
    pub preparing: bool,
}

impl EngineHandle {
    /// `prewarm = true` 时，若本地模型已存在则立即在后台加载并跑一张空图预热；
    /// 模型缺失时不联网，等用户打开公式识别弹窗再按需下载。
    pub fn spawn(ctx: egui::Context, prewarm: bool) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCommand>();
        let (evt_tx, evt_rx) = mpsc::channel::<EngineEvent>();
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel.clone();
        std::thread::Builder::new()
            .name("markd-formula-ocr".to_string())
            .spawn(move || worker_main(ctx, cmd_rx, evt_tx, cancel_worker, prewarm))
            .expect("spawn formula-ocr worker");
        Self {
            tx: cmd_tx,
            events: evt_rx,
            cancel,
            preparing: false,
        }
    }

    pub fn ensure_ready(&mut self) {
        self.cancel.store(false, Ordering::Relaxed);
        self.preparing = true;
        let _ = self.tx.send(EngineCommand::EnsureReady);
    }

    pub fn recognize(&mut self, request_id: u64, tensor: Vec<f32>) {
        let _ = self
            .tx
            .send(EngineCommand::Recognize { request_id, tensor });
    }

    pub fn delete_model(&mut self) {
        self.cancel.store(false, Ordering::Relaxed);
        let _ = self.tx.send(EngineCommand::DeleteModel);
    }

    pub fn cancel_download(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn worker_main(
    ctx: egui::Context,
    cmd_rx: Receiver<EngineCommand>,
    evt_tx: Sender<EngineEvent>,
    cancel: std::sync::Arc<AtomicBool>,
    prewarm: bool,
) {
    let send = |evt: EngineEvent| {
        let _ = evt_tx.send(evt);
        ctx.request_repaint();
    };
    let mut recognizer: Option<Recognizer> = None;

    if prewarm && download::model_present(&download::model_dir()) {
        // 启动预热：只加载本地缓存，不触发下载。
        send(EngineEvent::Progress(DownloadProgress {
            label: "正在预热公式识别引擎…".to_string(),
            done: 0,
            total: 1,
        }));
        match load_recognizer(&download::model_dir()) {
            Ok(mut rec) => {
                super::infer::warm_up(&mut rec);
                recognizer = Some(rec);
                send(EngineEvent::Ready);
            }
            Err(e) => {
                // 留给弹窗打开时重试/重下，不在启动阶段弹错误。
                let _ = e;
            }
        }
    }

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            EngineCommand::EnsureReady => {
                match ensure_recognizer(&mut recognizer, &cancel, &send) {
                    Ok(()) => send(EngineEvent::Ready),
                    Err(OcrError::Cancelled) => send(EngineEvent::Error {
                        request_id: None,
                        message: "已取消下载".to_string(),
                        cancelled: true,
                    }),
                    Err(e) => send(EngineEvent::Error {
                        request_id: None,
                        message: e.to_string(),
                        cancelled: false,
                    }),
                }
            }
            EngineCommand::Recognize { request_id, tensor } => {
                if recognizer.is_none() {
                    if let Err(e) = ensure_recognizer(&mut recognizer, &cancel, &send) {
                        let cancelled = matches!(e, OcrError::Cancelled);
                        send(EngineEvent::Error {
                            request_id: Some(request_id),
                            message: e.to_string(),
                            cancelled,
                        });
                        continue;
                    }
                }
                let Some(rec) = recognizer.as_mut() else {
                    send(EngineEvent::Error {
                        request_id: Some(request_id),
                        message: "识别引擎尚未就绪".to_string(),
                        cancelled: false,
                    });
                    continue;
                };
                let start = Instant::now();
                match rec.recognize(&tensor) {
                    Ok(latex) => send(EngineEvent::Result {
                        request_id,
                        latex,
                        elapsed_ms: start.elapsed().as_millis() as u64,
                    }),
                    Err(e) => send(EngineEvent::Error {
                        request_id: Some(request_id),
                        message: e.to_string(),
                        cancelled: false,
                    }),
                }
            }
            EngineCommand::DeleteModel => {
                // 先释放 session 再删文件，避免 Windows 上文件被占用无法删除。
                recognizer = None;
                match download::remove_cached_model() {
                    Ok(freed) => send(EngineEvent::ModelDeleted { freed }),
                    Err(e) => send(EngineEvent::Error {
                        request_id: None,
                        message: e.to_string(),
                        cancelled: false,
                    }),
                }
            }
        }
    }
}

fn load_recognizer(dir: &std::path::Path) -> Result<Recognizer, OcrError> {
    let ort_lib: Option<PathBuf> = download::ort_runtime_lib();
    Recognizer::from_dir(dir, ort_lib.as_deref())
}

fn ensure_recognizer(
    recognizer: &mut Option<Recognizer>,
    cancel: &AtomicBool,
    send: &impl Fn(EngineEvent),
) -> Result<(), OcrError> {
    if recognizer.is_some() {
        return Ok(());
    }
    cancel.store(false, Ordering::Relaxed);
    let dir = download::ensure_ready(cancel, |p| send(EngineEvent::Progress(p)))?;
    send(EngineEvent::Progress(DownloadProgress {
        label: "正在加载识别模型…".to_string(),
        done: 0,
        total: 1,
    }));
    let mut rec = load_recognizer(&dir)?;
    send(EngineEvent::Progress(DownloadProgress {
        label: "正在预热公式识别引擎…".to_string(),
        done: 0,
        total: 1,
    }));
    super::infer::warm_up(&mut rec);
    *recognizer = Some(rec);
    Ok(())
}

/// 测试/工具：等待事件直到条件满足或超时。
pub fn wait_for_event(
    rx: &Receiver<EngineEvent>,
    timeout: Duration,
    mut pred: impl FnMut(&EngineEvent) -> bool,
) -> Option<EngineEvent> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(evt) if pred(&evt) => return Some(evt),
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
    None
}
