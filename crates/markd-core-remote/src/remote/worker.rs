//! FTP 后台工作线程：所有阻塞网络操作都在线程里串行执行，界面只收发消息。

use super::client::FtpClient;
use super::listing::FtpEntry;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// 传输方向（用于界面进度条文案）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferKind {
    Download,
    Upload,
}

impl TransferKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Download => "下载",
            Self::Upload => "上传",
        }
    }
}

/// 界面发往后台线程的请求。
pub enum FtpRequest {
    Connect {
        host: String,
        port: u16,
        username: String,
        password: String,
        initial_dir: Option<String>,
    },
    List {
        path: String,
    },
    Download {
        remote: String,
        local: PathBuf,
        total: Option<u64>,
    },
    Upload {
        local: PathBuf,
        remote: String,
    },
    CreateDir {
        path: String,
    },
    Delete {
        path: String,
        is_dir: bool,
    },
    Disconnect,
}

/// 后台线程回传界面的事件。
#[derive(Debug)]
pub enum FtpEvent {
    Connected {
        host: String,
        port: u16,
        username: String,
        path: String,
        entries: Vec<FtpEntry>,
    },
    Listed {
        path: String,
        entries: Vec<FtpEntry>,
    },
    Progress {
        kind: TransferKind,
        name: String,
        done: u64,
        total: Option<u64>,
    },
    Transferred {
        kind: TransferKind,
        remote: String,
        local: PathBuf,
        bytes: u64,
    },
    DirCreated {
        path: String,
    },
    Deleted {
        path: String,
    },
    Disconnected,
    Error {
        context: String,
        message: String,
    },
}

/// 后台 FTP 工作线程句柄：`requests` 用来下指令，`events` 在主线程每帧轮询。
pub struct FtpWorker {
    pub requests: Sender<FtpRequest>,
    pub events: Receiver<FtpEvent>,
}

impl FtpWorker {
    /// 启动后台线程。`wake` 在每次发出事件后调用（通常是 `ctx.request_repaint()`），
    /// 让界面即使静置也能及时收到连接/进度变化。
    pub fn spawn(wake: impl Fn() + Send + 'static) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<FtpRequest>();
        let (evt_tx, evt_rx) = mpsc::channel::<FtpEvent>();
        std::thread::Builder::new()
            .name("markd-ftp".to_string())
            .spawn(move || worker_loop(req_rx, evt_tx, wake))
            .expect("spawn markd ftp worker");
        Self {
            requests: req_tx,
            events: evt_rx,
        }
    }
}

fn worker_loop(requests: Receiver<FtpRequest>, events: Sender<FtpEvent>, wake: impl Fn() + Send) {
    let emit = |ev: FtpEvent| {
        let _ = events.send(ev);
        wake();
    };
    let mut client: Option<FtpClient> = None;
    while let Ok(req) = requests.recv() {
        match req {
            FtpRequest::Connect {
                host,
                port,
                username,
                password,
                initial_dir,
            } => {
                if let Some(old) = client.take() {
                    old.quit();
                }
                match FtpClient::connect(&host, port, &username, &password, initial_dir.as_deref())
                {
                    Ok(mut c) => {
                        let path = c.current_dir().to_string();
                        let mut entries = Vec::new();
                        let mut list_err = None;
                        match c.list_current() {
                            Ok(list) => entries = list,
                            Err(e) => list_err = Some(e.to_string()),
                        }
                        emit(FtpEvent::Connected {
                            host,
                            port,
                            username,
                            path,
                            entries,
                        });
                        if let Some(message) = list_err {
                            emit(FtpEvent::Error {
                                context: "读取目录失败".to_string(),
                                message,
                            });
                        }
                        client = Some(c);
                    }
                    Err(e) => emit(FtpEvent::Error {
                        context: "连接失败".to_string(),
                        message: e.to_string(),
                    }),
                }
            }
            FtpRequest::List { path } => {
                let Some(c) = client.as_mut() else {
                    emit(FtpEvent::Error {
                        context: "读取目录失败".to_string(),
                        message: "尚未连接服务器".to_string(),
                    });
                    continue;
                };
                let result = c.change_dir(&path).and_then(|real| {
                    let entries = c.list_current()?;
                    Ok((real, entries))
                });
                match result {
                    Ok((real, entries)) => emit(FtpEvent::Listed {
                        path: real,
                        entries,
                    }),
                    Err(e) => emit(FtpEvent::Error {
                        context: "读取目录失败".to_string(),
                        message: e.to_string(),
                    }),
                }
            }
            FtpRequest::Download {
                remote,
                local,
                total,
            } => {
                let Some(c) = client.as_mut() else {
                    emit(FtpEvent::Error {
                        context: "下载失败".to_string(),
                        message: "尚未连接服务器".to_string(),
                    });
                    continue;
                };
                let name = remote.rsplit('/').next().unwrap_or(&remote).to_string();
                let mut last_emit = Instant::now() - Duration::from_secs(1);
                let wake_ref = &wake;
                let evt_ref = &events;
                let result = c.download(&remote, &local, total, |done, total| {
                    if done == 0
                        || total == Some(done)
                        || last_emit.elapsed() >= Duration::from_millis(60)
                    {
                        last_emit = Instant::now();
                        let _ = evt_ref.send(FtpEvent::Progress {
                            kind: TransferKind::Download,
                            name: name.clone(),
                            done,
                            total,
                        });
                        wake_ref();
                    }
                });
                match result {
                    Ok(bytes) => emit(FtpEvent::Transferred {
                        kind: TransferKind::Download,
                        remote,
                        local,
                        bytes,
                    }),
                    Err(e) => emit(FtpEvent::Error {
                        context: "下载失败".to_string(),
                        message: e.to_string(),
                    }),
                }
            }
            FtpRequest::Upload { local, remote } => {
                let Some(c) = client.as_mut() else {
                    emit(FtpEvent::Error {
                        context: "上传失败".to_string(),
                        message: "尚未连接服务器".to_string(),
                    });
                    continue;
                };
                let name = local
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| remote.clone());
                let mut last_emit = Instant::now() - Duration::from_secs(1);
                let wake_ref = &wake;
                let evt_ref = &events;
                let result = c.upload(&local, &remote, |done, total| {
                    if done == 0
                        || total == Some(done)
                        || last_emit.elapsed() >= Duration::from_millis(60)
                    {
                        last_emit = Instant::now();
                        let _ = evt_ref.send(FtpEvent::Progress {
                            kind: TransferKind::Upload,
                            name: name.clone(),
                            done,
                            total,
                        });
                        wake_ref();
                    }
                });
                match result {
                    Ok(bytes) => emit(FtpEvent::Transferred {
                        kind: TransferKind::Upload,
                        remote,
                        local,
                        bytes,
                    }),
                    Err(e) => emit(FtpEvent::Error {
                        context: "上传失败".to_string(),
                        message: e.to_string(),
                    }),
                }
            }
            FtpRequest::CreateDir { path } => {
                let Some(c) = client.as_mut() else {
                    emit(FtpEvent::Error {
                        context: "新建文件夹失败".to_string(),
                        message: "尚未连接服务器".to_string(),
                    });
                    continue;
                };
                match c.create_dir(&path) {
                    Ok(()) => emit(FtpEvent::DirCreated { path }),
                    Err(e) => emit(FtpEvent::Error {
                        context: "新建文件夹失败".to_string(),
                        message: e.to_string(),
                    }),
                }
            }
            FtpRequest::Delete { path, is_dir } => {
                let Some(c) = client.as_mut() else {
                    emit(FtpEvent::Error {
                        context: "删除失败".to_string(),
                        message: "尚未连接服务器".to_string(),
                    });
                    continue;
                };
                match c.delete(&path, is_dir) {
                    Ok(()) => emit(FtpEvent::Deleted { path }),
                    Err(e) => emit(FtpEvent::Error {
                        context: "删除失败".to_string(),
                        message: e.to_string(),
                    }),
                }
            }
            FtpRequest::Disconnect => {
                if let Some(c) = client.take() {
                    c.quit();
                }
                emit(FtpEvent::Disconnected);
            }
        }
    }
    if let Some(c) = client.take() {
        c.quit();
    }
}
