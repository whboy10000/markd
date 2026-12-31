//! SFTP 提供方（自建 Linux 服务器 / 群晖 SSH / NAS）。
//!
//! 纯 Rust 实现：`russh`（SSH 传输）+ `russh-sftp`（SFTP 协议），不 fork 系统 `sftp` 进程。
//! 对外是同步接口（与 `StorageProvider` 一致）：内部持有一个单 worker 的 tokio 运行时，
//! 连接常驻并 keep-alive，断线后下一次操作自动重连一次。
//!
//! SFTP 协议本身没有 ETag 与条件写，因此：
//! - `etag` 由 `大小 + mtime（秒）` 合成（同秒内同大小覆盖的极端情况靠 manifest hash 兜底）；
//! - `WriteCond::IfAbsent` 用 SFTP 的 `EXCL`（`OpenFlags::CREATE | EXCLUDE`）语义真实生效；
//! - `WriteCond::IfMatch` 先 stat 比对合成 ETag 再写（非原子，仅作最佳努力，probe 会把它判为不可靠）。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Caps, RemoteEntry, RemoteStat, StorageProvider, WriteCond};
use crate::error::{CloudError, Result};
use crate::model::normalize_rel;

type SftpResult<T> = std::result::Result<T, russh_sftp::client::error::Error>;

struct ClientHandler;

impl russh::client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        // 与常见 SFTP 客户端一致：首次连接接受主机密钥（用户配置的是自己的服务器 IP/域名）。
        Ok(true)
    }
}

struct Conn {
    sftp: Arc<russh_sftp::client::SftpSession>,
    _handle: Arc<russh::client::Handle<ClientHandler>>,
}

struct Params {
    host: String,
    port: u16,
    username: String,
    password: String,
    private_key_path: Option<String>,
}

pub struct SftpProvider {
    rt: tokio::runtime::Runtime,
    params: Params,
    conn: Mutex<Option<Conn>>,
    /// 用户云目录的远端绝对路径（无末尾 `/`）。
    base: String,
    caps: Caps,
}

impl SftpProvider {
    pub fn new(
        endpoint: &str,
        port: u16,
        base: &str,
        username: &str,
        password: &str,
        private_key_path: Option<&str>,
        _lan_endpoint: Option<&str>,
    ) -> Result<Self> {
        let host = endpoint
            .trim()
            .trim_start_matches("sftp://")
            .trim_start_matches("ssh://")
            .trim_end_matches('/')
            .to_string();
        if host.is_empty() {
            return Err(CloudError::Config("SFTP 服务器地址不能为空".into()));
        }
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .thread_name("markd-sftp")
            .build()
            .map_err(|e| CloudError::Provider(format!("创建 SFTP 运行时失败：{e}")))?;
        let base = {
            let b = base.trim().trim_end_matches('/');
            if b.is_empty() {
                "/".to_string()
            } else if b.starts_with('/') {
                b.to_string()
            } else {
                format!("/{b}")
            }
        };
        let p = Self {
            rt,
            params: Params {
                host,
                port: if port == 0 { 22 } else { port },
                username: username.trim().to_string(),
                password: password.to_string(),
                private_key_path: private_key_path
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty()),
            },
            conn: Mutex::new(None),
            base: base.clone(),
            caps: Caps {
                range_read: true,
                conditional_write: false,
                server_move: true,
                presign: false,
                cdn: false,
                listing_etag: true,
                zstd: false,
            },
        };
        // 构造即建连（失败延迟到第一次操作报错，方便「保存配置」与「测试连接」分开）
        Ok(p)
    }

    fn remote_path(&self, rel: &str) -> Result<String> {
        let rel = normalize_rel(rel)?;
        if rel.is_empty() {
            Ok(self.base.clone())
        } else if self.base == "/" {
            Ok(format!("/{rel}"))
        } else {
            Ok(format!("{}/{rel}", self.base))
        }
    }

    /// 取当前连接；没有则建连。
    fn connected(&self) -> Result<Arc<Conn>> {
        let mut guard = self.conn.lock().map_err(|_| CloudError::Provider("SFTP 锁中毒".into()))?;
        if let Some(c) = guard.as_ref() {
            if !c._handle.is_closed() {
                return Ok(Arc::new(Conn {
                    sftp: c.sftp.clone(),
                    _handle: c._handle.clone(),
                }));
            }
        }
        let (sftp, handle) = self.rt.block_on(connect(&self.params))?;
        let arc = Arc::new(Conn {
            sftp,
            _handle: Arc::new(handle),
        });
        *guard = Some(Conn {
            sftp: arc.sftp.clone(),
            _handle: arc._handle.clone(),
        });
        Ok(arc)
    }

    fn drop_conn(&self) {
        if let Ok(mut g) = self.conn.lock() {
            *g = None;
        }
    }

}

async fn connect(
    p: &Params,
) -> Result<(Arc<russh_sftp::client::SftpSession>, russh::client::Handle<ClientHandler>)> {
    let mut cfg = russh::client::Config::default();
    cfg.inactivity_timeout = Some(Duration::from_secs(300));
    cfg.keepalive_interval = Some(Duration::from_secs(20));
    cfg.keepalive_max = 3;
    cfg.nodelay = true;
    let config = Arc::new(cfg);
    let addr = (p.host.as_str(), p.port);
    let mut handle = tokio::time::timeout(
        Duration::from_secs(8),
        russh::client::connect(config, addr, ClientHandler),
    )
    .await
    .map_err(|_| CloudError::Transport(format!("连接 SFTP {}:{} 超时", p.host, p.port)))?
    .map_err(|e| CloudError::Transport(format!("连接 SFTP {}:{} 失败：{e}", p.host, p.port)))?;

    // 认证：优先私钥，其次密码
    let mut authed = false;
    if let Some(key_path) = &p.private_key_path {
        let key = russh::keys::load_secret_key(key_path, None)
            .map_err(|e| CloudError::Auth(format!("读取 SFTP 私钥失败：{e}")))?;
        let with_alg = russh::keys::PrivateKeyWithHashAlg::new(Arc::new(key), None);
        let res = tokio::time::timeout(
            Duration::from_secs(8),
            handle.authenticate_publickey(p.username.clone(), with_alg),
        )
        .await
        .map_err(|_| CloudError::Auth("SFTP 公钥认证超时".into()))?
        .map_err(|e| CloudError::Auth(format!("SFTP 公钥认证失败：{e}")))?;
        authed = res.success();
    }
    if !authed {
        let res = tokio::time::timeout(
            Duration::from_secs(8),
            handle.authenticate_password(p.username.clone(), p.password.clone()),
        )
        .await
        .map_err(|_| CloudError::Auth("SFTP 密码认证超时".into()))?
        .map_err(|e| CloudError::Auth(format!("SFTP 密码认证失败：{e}")))?;
        if !res.success() {
            return Err(CloudError::Auth("SFTP 用户名或密码错误".into()));
        }
    }

    let channel = tokio::time::timeout(Duration::from_secs(8), handle.channel_open_session())
        .await
        .map_err(|_| CloudError::Transport("打开 SSH 会话超时".into()))?
        .map_err(|e| CloudError::Transport(format!("打开 SSH 会话失败：{e}")))?;
    tokio::time::timeout(Duration::from_secs(8), channel.request_subsystem(true, "sftp"))
        .await
        .map_err(|_| CloudError::Transport("请求 SFTP 子系统超时".into()))?
        .map_err(|e| CloudError::Transport(format!("请求 SFTP 子系统失败：{e}")))?;
    let sftp = tokio::time::timeout(Duration::from_secs(10), russh_sftp::client::SftpSession::new(channel.into_stream()))
        .await
        .map_err(|_| CloudError::Transport("SFTP 握手超时（服务器可能未开启 sftp 子系统）".into()))?
        .map_err(|e| CloudError::Transport(format!("SFTP 会话建立失败：{e}")))?;
    sftp.set_timeout(30);
    Ok((Arc::new(sftp), handle))
}

fn err_code(e: &russh_sftp::client::error::Error) -> Option<russh_sftp::protocol::StatusCode> {
    match e {
        russh_sftp::client::error::Error::Status(s) => Some(s.status_code),
        _ => None,
    }
}

fn is_conn_lost(e: &russh_sftp::client::error::Error) -> bool {
    use russh_sftp::protocol::StatusCode as S;
    matches!(e, russh_sftp::client::error::Error::Timeout | russh_sftp::client::error::Error::IO(_))
        || matches!(err_code(e), Some(S::NoConnection | S::ConnectionLost))
}

fn map_err(e: russh_sftp::client::error::Error) -> CloudError {
    use russh_sftp::protocol::StatusCode as S;
    match err_code(&e) {
        Some(S::NoSuchFile) => CloudError::NotFound(e.to_string()),
        Some(S::PermissionDenied) => CloudError::Auth(format!("SFTP 权限不足：{e}")),
        _ => {
            let s = e.to_string();
            if s.to_ascii_lowercase().contains("timeout") {
                CloudError::Transport(s)
            } else {
                CloudError::Provider(format!("SFTP：{s}"))
            }
        }
    }
}

fn synth_etag(size: u64, mtime: Option<u32>) -> String {
    format!("\"{:x}-{:x}\"", size, mtime.unwrap_or(0))
}

fn is_not_found(e: &russh_sftp::client::error::Error) -> bool {
    use russh_sftp::protocol::StatusCode as S;
    matches!(err_code(e), Some(S::NoSuchFile))
}

impl SftpProvider {
    fn list_sync(
        rt: &tokio::runtime::Runtime,
        sftp: &russh_sftp::client::SftpSession,
        base: &str,
        rel_dir: &str,
        recursive: bool,
        out: &mut Vec<RemoteEntry>,
    ) -> Result<()> {
        let dir_path = if rel_dir.is_empty() {
            if base == "/" {
                "/".to_string()
            } else {
                base.to_string()
            }
        } else {
            format!("{}/{}", base.trim_end_matches('/'), rel_dir)
        };
        let rd = match rt.block_on(sftp.read_dir(&dir_path)) {
            Ok(r) => r,
            Err(e) if is_not_found(&e) => return Ok(()),
            Err(e) => return Err(map_err(e)),
        };
        for entry in rd {
            let name = entry.file_name();
            let name = String::from_utf8_lossy(name.as_bytes()).to_string();
            if name == "." || name == ".." || name.starts_with(".tmp-") {
                continue;
            }
            let meta = entry.metadata();
            let is_dir = meta.file_type().is_dir();
            let rel = if rel_dir.is_empty() {
                name.clone()
            } else {
                format!("{rel_dir}/{name}")
            };
            let size = meta.size.unwrap_or(0);
            let mtime = meta.mtime;
            out.push(RemoteEntry {
                rel: rel.clone(),
                size: if is_dir { 0 } else { size },
                etag: if is_dir {
                    None
                } else {
                    Some(synth_etag(size, mtime))
                },
                modified_ms: mtime.map(|s| s as i64 * 1000),
                is_dir,
            });
            if recursive && is_dir {
                Self::list_sync(rt, sftp, base, &rel, true, out)?;
            }
        }
        Ok(())
    }
}

impl StorageProvider for SftpProvider {
    fn kind_tag(&self) -> &'static str {
        "sftp"
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn stat(&self, rel: &str) -> Result<Option<RemoteStat>> {
        let path = self.remote_path(rel)?;
        let conn = self.connected()?;
        match self.rt.block_on(conn.sftp.metadata(&path)) {
            Ok(m) => {
                let size = m.size.unwrap_or(0);
                Ok(Some(RemoteStat {
                    size: if m.file_type().is_dir() { 0 } else { size },
                    etag: Some(synth_etag(size, m.mtime)),
                    modified_ms: m.mtime.map(|s| s as i64 * 1000),
                }))
            }
            Err(e) if is_not_found(&e) => Ok(None),
            Err(e) => Err(map_err(e)),
        }
    }

    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<RemoteEntry>> {
        let prefix = normalize_rel(prefix)?;
        let conn = self.connected()?;
        // 第一次使用：确保用户云目录存在
        if prefix.is_empty() {
            let base = self.base.clone();
            let rt = &self.rt;
            let sftp = conn.sftp.clone();
            rt.block_on(async move { Self::mkdir_all_async(&sftp, &base).await })?;
        }
        let mut out = Vec::new();
        Self::list_sync(&self.rt, &conn.sftp, &self.base, &prefix, recursive, &mut out)?;
        Ok(out)
    }

    fn get_range(&self, rel: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)> {
        use tokio::io::{AsyncReadExt, AsyncSeekExt};
        let path = self.remote_path(rel)?;
        let conn = self.connected()?;
        let total = match self.rt.block_on(conn.sftp.metadata(&path)) {
            Ok(m) => Some(m.size.unwrap_or(0)),
            Err(e) if is_not_found(&e) => return Err(CloudError::NotFound(rel.to_string())),
            Err(e) => return Err(map_err(e)),
        };
        let res: SftpResult<Vec<u8>> = self.rt.block_on(async {
            let mut file = conn.sftp.open(&path).await?;
            if start > 0 {
                file.seek(std::io::SeekFrom::Start(start)).await?;
            }
            let want = match (end_inclusive, total) {
                (Some(end), _) if end >= start => Some(end - start + 1),
                (None, Some(tot)) if tot > start => Some(tot - start),
                _ => None,
            };
            let mut buf = Vec::new();
            match want {
                Some(n) => {
                    let mut take = file.take(n);
                    take.read_to_end(&mut buf).await?;
                }
                None => {
                    file.read_to_end(&mut buf).await?;
                }
            }
            Ok(buf)
        });
        let data = res.map_err(map_err)?;
        Ok((data, total))
    }

    fn put(&self, rel: &str, data: &[u8], cond: WriteCond) -> Result<RemoteStat> {
        use tokio::io::AsyncWriteExt;
        let rel_norm = normalize_rel(rel)?;
        if rel_norm.is_empty() {
            return Err(CloudError::InvalidPath("不能写入根目录".into()));
        }
        let path = self.remote_path(&rel_norm)?;
        let conn = self.connected()?;

        // IfMatch：非原子，先比对再写（probe 会把 conditional_write 判为不可靠）
        if let WriteCond::IfMatch(expect) = &cond {
            let cur = match self.rt.block_on(conn.sftp.metadata(&path)) {
                Ok(m) => Some(synth_etag(m.size.unwrap_or(0), m.mtime)),
                Err(e) if is_not_found(&e) => None,
                Err(e) => return Err(map_err(e)),
            };
            if cur.as_deref() != Some(expect.as_str()) {
                return Err(CloudError::PreconditionFailed);
            }
        }

        // 父目录
        if let Some((parent, _)) = rel_norm.rsplit_once('/') {
            let parent_path = self.remote_path(parent)?;
            let sftp = conn.sftp.clone();
            self.rt.block_on(Self::mkdir_all_async(&sftp, &parent_path))?;
        }

        // 先写临时文件再 rename（原子替换；IfAbsent 用 EXCL 直接创建目标）
        let is_abs =
            matches!(cond, WriteCond::IfAbsent) && !matches!(self.rt.block_on(conn.sftp.try_exists(&path)), Ok(true));
        let wpath = if is_abs {
            path.clone()
        } else {
            format!("{}.tmp-{}", path, uuid::Uuid::new_v4())
        };
        let write_res: SftpResult<()> = self.rt.block_on(async {
            use russh_sftp::protocol::OpenFlags;
            let flags = if is_abs {
                OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE
            } else {
                OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::TRUNCATE
            };
            let mut file = conn.sftp.open_with_flags(&wpath, flags).await?;
            file.write_all(data).await?;
            file.sync_all().await?;
            file.close().await.ok();
            Ok(())
        });
        match write_res {
            Ok(()) => {}
            Err(e) => {
                if is_conn_lost(&e) {
                    self.drop_conn();
                }
                // IfAbsent 撞上已存在：EXCL 在 OpenSSH 上返回 Failure
                if matches!(cond, WriteCond::IfAbsent) && !is_conn_lost(&e) {
                    return Err(CloudError::PreconditionFailed);
                }
                return Err(map_err(e));
            }
        }
        if !is_abs {
            // 覆盖已有对象：OpenSSH 的 SFTP RENAME 在目标已存在时会失败，先删目标再改名；
            // 若仍失败则退回 OpenSSH 扩展 posix-rename（原子替换）。
            let _ = self.rt.block_on(conn.sftp.remove_file(&path));
            if let Err(e) = self.rt.block_on(conn.sftp.rename(&wpath, &path)) {
                if self.rt.block_on(conn.sftp.posix_rename(&wpath, &path)).is_err() {
                    let _ = self.rt.block_on(conn.sftp.remove_file(&wpath));
                    return Err(map_err(e));
                }
            }
        }
        let m = self.rt.block_on(conn.sftp.metadata(&path)).map_err(map_err)?;
        Ok(RemoteStat {
            size: m.size.unwrap_or(data.len() as u64),
            etag: Some(synth_etag(m.size.unwrap_or(data.len() as u64), m.mtime)),
            modified_ms: m.mtime.map(|s| s as i64 * 1000),
        })
    }

    fn delete(&self, rel: &str) -> Result<()> {
        let path = self.remote_path(rel)?;
        let conn = self.connected()?;
        match self.rt.block_on(conn.sftp.remove_file(&path)) {
            Ok(()) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            Err(e) => {
                // 目录也尝试 rmdir（空目录）
                match self.rt.block_on(conn.sftp.remove_dir(&path)) {
                    Ok(()) => Ok(()),
                    Err(e2) if is_not_found(&e2) => Ok(()),
                    Err(_) => Err(map_err(e)),
                }
            }
        }
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        let from_p = self.remote_path(from)?;
        let to_p = self.remote_path(to)?;
        let conn = self.connected()?;
        if let Some((parent, _)) = to.rsplit_once('/') {
            if !parent.is_empty() {
                let parent_rel = normalize_rel(parent)?;
                let parent_path = self.remote_path(&parent_rel)?;
                let sftp = conn.sftp.clone();
                self.rt.block_on(Self::mkdir_all_async(&sftp, &parent_path))?;
            }
        }
        // 目标若已存在，OpenSSH 的普通 rename 会失败：先删目标再改名（与「覆盖目标」语义一致）
        let _ = self.rt.block_on(conn.sftp.remove_file(&to_p));
        match self.rt.block_on(conn.sftp.rename(&from_p, &to_p)) {
            Ok(()) => Ok(()),
            Err(e) => {
                // 退回 POSIX rename（openssh posix-rename@openssh.com）
                match self.rt.block_on(conn.sftp.posix_rename(&from_p, &to_p)) {
                    Ok(_) => Ok(()),
                    Err(_) => Err(map_err(e)),
                }
            }
        }
    }

    fn mkdir(&self, rel: &str) -> Result<()> {
        let path = self.remote_path(rel)?;
        let conn = self.connected()?;
        let sftp = conn.sftp.clone();
        self.rt.block_on(Self::mkdir_all_async(&sftp, &path))
    }
}

impl SftpProvider {
    async fn mkdir_all_async(sftp: &russh_sftp::client::SftpSession, path: &str) -> Result<()> {
        // 快速路径：目录已存在时一次 stat 就返回，避免每次上传 / 列目录都把整条路径逐级
        // mkdir + stat 一遍（高延迟远程 SFTP 上会放大成几十次串行往返，连接测试像卡住）。
        if let Ok(m) = sftp.metadata(path).await {
            if m.file_type().is_dir() {
                return Ok(());
            }
        }
        // 父目录通常已存在：直接建目标目录只需一次 RTT。
        match sftp.create_dir(path).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                if let Ok(m) = sftp.metadata(path).await {
                    if m.file_type().is_dir() {
                        return Ok(());
                    }
                }
                // 路径中间层级缺失（首次初始化云目录）：退回逐级创建。
                let mut acc = String::new();
                for seg in path.split('/').filter(|s| !s.is_empty()) {
                    acc.push('/');
                    acc.push_str(seg);
                    match sftp.create_dir(&acc).await {
                        Ok(()) => {}
                        Err(e) => match sftp.metadata(&acc).await {
                            Ok(m) if m.file_type().is_dir() => {}
                            _ => return Err(map_err(e)),
                        },
                    }
                }
                let _ = e;
                Ok(())
            }
        }
    }
}
