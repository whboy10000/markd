//! `StorageProvider`：原始存储抽象（相对路径以「用户云目录」为根）。
//!
//! 每个 provider 实例的根目录固定为 `<存储根>/<root_prefix>/users/<user_dir>/`，
//! provider 只接受相对该目录的 `rel`（如 `notes/工作/周报.md`、`.markd/manifest.json`），
//! 路径经 [`normalize_rel`] 规范化并拒绝逃出根目录的写法。

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{CloudError, Result};
use crate::model::{ProviderConfig, ProviderKind};
use crate::paths::now_ms;

pub mod local_dir;
pub mod official_probe;
pub mod s3;
#[cfg(feature = "sftp")]
pub mod sftp;
pub mod webdav;

/// 存储能力位（连接测试时实测得出，而不是只看类型）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caps {
    /// 支持按字节区间读（首段优先的前提）。
    pub range_read: bool,
    /// 支持 If-Match / If-None-Match 条件写。
    pub conditional_write: bool,
    /// 支持服务端重命名/移动。
    pub server_move: bool,
    /// 支持预签名 URL 直传/直下。
    pub presign: bool,
    /// 有 CDN 加速。
    pub cdn: bool,
    /// 列表能给出 ETag / 修改时间。
    pub listing_etag: bool,
    /// 支持 zstd 内容编码协商。
    pub zstd: bool,
}

/// 写入时的并发前置条件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteCond {
    None,
    /// 仅当当前对象的 ETag 等于给定值时才写（不存在则失败）。
    IfMatch(String),
    /// 仅当对象不存在时才写（独占创建）。
    IfAbsent,
}

/// 远端对象 stat。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteStat {
    pub size: u64,
    pub etag: Option<String>,
    pub modified_ms: Option<i64>,
}

/// 远端目录项（`rel` 相对用户云目录根）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteEntry {
    pub rel: String,
    pub size: u64,
    pub etag: Option<String>,
    pub modified_ms: Option<i64>,
    pub is_dir: bool,
}

/// 连接测试的一步结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeStep {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

/// 连接测试报告。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeReport {
    pub steps: Vec<ProbeStep>,
    pub caps: Caps,
    /// 往返时延（毫秒），连接测试中测一次小文件读得到。
    pub rtt_ms: Option<u64>,
    /// 实测吞吐（字节/秒）。
    pub throughput_bps: Option<u64>,
}

impl ProbeReport {
    pub fn all_ok(&self) -> bool {
        self.steps.iter().all(|s| s.ok)
    }
}

/// 原始存储提供方。
pub trait StorageProvider: Send + Sync {
    /// 类型标签：official / local_dir / webdav / s3 / sftp。
    fn kind_tag(&self) -> &'static str;

    /// 能力位（由构造方探测后写入，见 [`run_probe`]）。
    fn caps(&self) -> Caps;

    /// 读取对象元数据；不存在返回 `Ok(None)`。
    fn stat(&self, rel: &str) -> Result<Option<RemoteStat>>;

    /// 列出 `prefix` 目录/前缀下的条目。`recursive=false` 只列直接子项。
    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<RemoteEntry>>;

    /// 按字节区间读取（`end_inclusive` 为 `None` 时读到末尾）。
    /// 返回 `(数据, 对象总大小)`；总大小在服务端未给出时为 `None`。
    fn get_range(&self, rel: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)>;

    /// 整文件读取（默认走 `get_range(0, None)`）。
    fn get(&self, rel: &str) -> Result<Vec<u8>> {
        Ok(self.get_range(rel, 0, None)?.0)
    }

    /// 写入整个对象（覆盖），按 `cond` 做并发检查；返回写入后的 stat。
    fn put(&self, rel: &str, data: &[u8], cond: WriteCond) -> Result<RemoteStat>;

    /// 删除对象（不存在视为成功）。
    fn delete(&self, rel: &str) -> Result<()>;

    /// 重命名/移动（覆盖目标）。目标父目录不存在时应自动创建。
    fn rename(&self, from: &str, to: &str) -> Result<()>;

    /// 创建目录（已存在视为成功）。
    fn mkdir(&self, rel: &str) -> Result<()>;
}

/// 读取 03 号能力：与 zstd 无关，这里给默认实现方便未来扩展。
pub fn body_supports_range(have: usize, total: Option<u64>) -> bool {
    match total {
        Some(t) => (have as u64) < t,
        None => false,
    }
}

/// 构造一个 provider（官方云盘不走这里，官方由 `OfficialBackend` 直接对接后端）。
///
/// `account_dir` 是已解析好的用户云目录内的 `users/<user_dir>` 名字（由配置给出）。
pub fn build_provider(config: &ProviderConfig, secret: &str) -> Result<Box<dyn StorageProvider>> {
    match &config.kind {
        ProviderKind::Official { .. } => {
            Err(CloudError::Unsupported("官方云盘由 OfficialBackend 直接对接，不走 StorageProvider".into()))
        }
        ProviderKind::LocalDir { root, .. } => {
            let (prefix, user_dir) = config.prefix_parts();
            let base = std::path::Path::new(root)
                .join(&prefix)
                .join("users")
                .join(&user_dir);
            Ok(Box::new(local_dir::LocalDirProvider::new(base)))
        }
        ProviderKind::WebDav { endpoint, root, .. } => {
            let (prefix, user_dir) = config.prefix_parts();
            let base_path = join_url_path(root, &format!("{prefix}/users/{user_dir}"));
            Ok(Box::new(webdav::WebDavProvider::new(
                endpoint,
                config.lan_endpoint.as_deref(),
                &base_path,
                &webdav_username(config),
                secret,
            )?))
        }
        ProviderKind::S3 {
            endpoint,
            bucket,
            region,
            path_style,
            access_key_id,
            ..
        } => {
            let (prefix, user_dir) = config.prefix_parts();
            let base_prefix = format!("{prefix}/users/{user_dir}");
            Ok(Box::new(s3::S3Provider::new(
                endpoint,
                bucket,
                region,
                *path_style,
                access_key_id,
                secret,
                &base_prefix,
            )?))
        }
        #[cfg(feature = "sftp")]
        ProviderKind::Sftp {
            endpoint,
            port,
            root,
            username,
            private_key_path,
            ..
        } => {
            let (prefix, user_dir) = config.prefix_parts();
            let base = posix_join(root, &format!("{prefix}/users/{user_dir}"));
            Ok(Box::new(sftp::SftpProvider::new(
                endpoint,
                *port,
                &base,
                username,
                secret,
                private_key_path.as_deref(),
                config.lan_endpoint.as_deref(),
            )?))
        }
        #[cfg(not(feature = "sftp"))]
        ProviderKind::Sftp { .. } => Err(CloudError::Unsupported(
            "本构建未启用 SFTP 支持（feature \"sftp\"）".into(),
        )),
    }
}

fn webdav_username(config: &ProviderConfig) -> String {
    match &config.kind {
        ProviderKind::WebDav { username, .. } => username.clone(),
        _ => String::new(),
    }
}

/// 拼接 URL 路径并去掉多余斜杠。
pub fn join_url_path(base: &str, tail: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    let t = tail.trim().trim_matches('/');
    match (b.is_empty(), t.is_empty()) {
        (true, true) => "/".to_string(),
        (false, true) => format!("{b}/"),
        (true, false) => format!("/{t}"),
        (false, false) => format!("{b}/{t}"),
    }
}

/// 拼接 POSIX 路径（SFTP 用）。
pub fn posix_join(base: &str, tail: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    let t = tail.trim().trim_matches('/');
    if b.is_empty() {
        format!("/{t}")
    } else if t.is_empty() {
        b.to_string()
    } else {
        format!("{b}/{t}")
    }
}

/// 通用连接测试：连通 → 写探针 → 读回 → 区间读 → 条件写 → 删除，并测一次 RTT 与吞吐。
///
/// 返回的 `caps` 是按实测结果修正后的能力位；调用方可据此决定是否接受该云盘。
pub fn run_probe(provider: &dyn StorageProvider) -> ProbeReport {
    let mut report = ProbeReport::default();
    let mut caps = provider.caps();

    let mut step = |name: &str, ok: bool, detail: String| {
        report.steps.push(ProbeStep {
            name: name.to_string(),
            ok,
            detail,
        });
    };

    // 1. 连通 + 列目录
    let t0 = Instant::now();
    match provider.list("", false) {
        Ok(entries) => step(
            "连接并列出目录",
            true,
            format!("根目录 {} 项", entries.len()),
        ),
        Err(e) => {
            step("连接并列出目录", false, e.to_string());
            report.caps = caps;
            return report;
        }
    }

    // 2. 写入探针
    let probe_name = format!(".markd/probe-{}.tmp", uuid::Uuid::new_v4());
    let payload: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(31) % 251) as u8)
        .collect();
    let tw = Instant::now();
    match provider.mkdir(".markd") {
        Ok(()) => {}
        Err(e) => {
            step("创建 .markd 目录", false, e.to_string());
        }
    }
    match provider.put(&probe_name, &payload, WriteCond::None) {
        Ok(st) => {
            let write_ms = tw.elapsed().as_millis() as u64;
            step("写入探针文件", true, format!("4 KB，用时 {write_ms} ms"));
            if st.size != payload.len() as u64 {
                step(
                    "写入大小核对",
                    false,
                    format!("期望 {}，实际 {}", payload.len(), st.size),
                );
            }
        }
        Err(e) => {
            step("写入探针文件", false, e.to_string());
            report.caps = caps;
            return report;
        }
    }

    // 3. 整文件读回 + RTT/吞吐（小样本，仅作量级估计）
    let tr = Instant::now();
    match provider.get(&probe_name) {
        Ok(data) if data == payload => {
            let read_us = tr.elapsed().as_micros().max(1) as u64;
            step(
                "读回并比对",
                true,
                format!("{} 字节一致，用时 {:.1} ms", data.len(), read_us as f64 / 1000.0),
            );
            let total = t0.elapsed().as_millis() as u64;
            report.rtt_ms = Some(total.max(1));
            report.throughput_bps = Some((payload.len() as u64) * 1_000_000 / read_us.max(1));
        }
        Ok(data) => step(
            "读回并比对",
            false,
            format!("内容不一致（期望 {} 字节，实际 {} 字节）", payload.len(), data.len()),
        ),
        Err(e) => step("读回并比对", false, e.to_string()),
    }

    // 4. 区间读
    match provider.get_range(&probe_name, 10, Some(19)) {
        Ok((part, _total)) if part == payload[10..20] => {
            step("分段读取（Range）", true, "支持".into());
            caps.range_read = true;
        }
        Ok((part, _)) => {
            step(
                "分段读取（Range）",
                true,
                format!("不支持精确分段（返回 {} 字节），降级为整文件读", part.len()),
            );
            caps.range_read = false;
        }
        Err(e) => {
            step(
                "分段读取（Range）",
                true,
                format!("不支持（{}），降级为整文件读", e),
            );
            caps.range_read = false;
        }
    }

    // 5. 条件写：错误 ETag 必须被拒绝；IfAbsent 对已存在对象必须失败。
    // 协议本身声明不支持条件写（如 SFTP）时无需再额外写两次去实测，直接记录并保留 false，
    // 避免远程连接测试平白多出多次串行往返。
    let (cond_ok, cond_detail) = if !caps.conditional_write {
        (false, "协议不支持原子条件写（将使用租约文件）".to_string())
    } else {
        let etag = provider.stat(&probe_name).ok().flatten().and_then(|s| s.etag);
        match &etag {
            Some(_) => {
                match provider.put(&probe_name, b"x", WriteCond::IfMatch("\"definitely-wrong\"".into())) {
                    Err(_) => {
                        if provider.put(&probe_name, b"x", WriteCond::IfAbsent).is_err() {
                            (true, "支持 If-Match / If-None-Match".to_string())
                        } else {
                            (false, "If-Match 生效但 If-None-Match 未生效".to_string())
                        }
                    }
                    Ok(_) => (false, "忽略 If-Match（将使用租约文件）".to_string()),
                }
            }
            None => (false, "对象无 ETag（将使用租约文件）".to_string()),
        }
    };
    caps.conditional_write = cond_ok && caps.conditional_write;
    step("条件写（If-Match / If-None-Match）", true, cond_detail);

    // 6. 删除并确认
    match provider.delete(&probe_name) {
        Ok(()) => match provider.stat(&probe_name) {
            Ok(None) => step("删除探针文件", true, "已清理".into()),
            Ok(Some(_)) => step("删除探针文件", false, "删除后对象仍然存在".into()),
            Err(e) => step("删除探针文件", false, e.to_string()),
        },
        Err(e) => step("删除探针文件", false, e.to_string()),
    }

    report.caps = caps;
    report
}

/// 一次上传结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadOutcome {
    pub rev: i64,
    pub hash: String,
    /// 云端已存在相同内容（秒传/no-op）。
    #[serde(default)]
    pub deduplicated: bool,
}

/// 读取 `x-markd-encoding`（或 HTTP 的 Content-Encoding）并按需 zstd 解码响应体。
pub fn decode_body_by_encoding(encoding: Option<&str>, body: Vec<u8>) -> Result<Vec<u8>> {
    match encoding.map(|e| e.trim().to_ascii_lowercase()) {
        Some(e) if e == "zstd" => zstd::stream::decode_all(&body[..])
            .map_err(|err| CloudError::Provider(format!("zstd 解码失败：{err}"))),
        _ => Ok(body),
    }
}

/// 解析 HTTP 日期（RFC 2822 / IMF-fixdate / RFC 850 等常见形式）→ 毫秒时间戳。
pub fn parse_http_date_ms(value: &str) -> Option<i64> {
    let v = value.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(v) {
        return Some(dt.timestamp_millis());
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(v) {
        return Some(dt.timestamp_millis());
    }
    for fmt in ["%a, %d %b %Y %H:%M:%S GMT", "%A, %d-%b-%y %H:%M:%S GMT"] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(v, fmt) {
            return Some(dt.and_utc().timestamp_millis());
        }
    }
    None
}

/// 当前 UTC 时间（供简单 time stamp 使用）。
pub fn utc_now_ms() -> i64 {
    now_ms()
}

/// 把 `std::io::Error` 转成 provider 错误（带上下文）。
pub fn io_err(ctx: &str, e: std::io::Error) -> CloudError {
    CloudError::Provider(format!("{ctx}：{e}"))
}

/// 判断是否连接超时一类可视为离线/重试的错误。
pub fn is_timeout_err(e: &str) -> bool {
    let l = e.to_ascii_lowercase();
    l.contains("timed out") || l.contains("timeout") || l.contains("connection refused") || l.contains("dns")
}

/// 供测试/调试：`Duration` → 毫秒。
pub fn dur_ms(d: Duration) -> u64 {
    d.as_millis() as u64
}
